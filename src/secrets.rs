// Mac et Linux : chiffrement des mots de passe (sous Windows, DPAPI s'en charge : voir passwords.rs).
//
// Les données sont chiffrées (AES-256-GCM) avec une clé tirée au hasard, gardée dans le trousseau du système :
// Trousseau d'accès sur Mac, trousseau du bureau (GNOME, KDE…) sous Linux. Certains Linux n'ont pas de trousseau : la clé
// va alors dans un fichier du profil que seul ton compte peut lire, comme le fait Firefox sans mot de passe principal.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Début des données chiffrées, suivi de l'endroit où est la clé, du nonce (12 octets) et du texte chiffré.
const MAGIC: &[u8] = b"LXS1";
const KEYRING: u8 = 1;
const FILE: u8 = 2;

/// Le trousseau n'a pas pu être lu (verrouillé, demande refusée) : ce qu'il protège n'est pas abîmé, juste fermé.
static LOCKED: AtomicBool = AtomicBool::new(false);

pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

type Key = [u8; 32];

fn new_key() -> Option<Key> {
    let mut k = [0u8; 32];
    getrandom::getrandom(&mut k).ok()?;
    Some(k)
}

#[cfg(not(test))]
fn from_keyring(create: bool) -> Option<Key> {
    static CACHE: Mutex<Option<Key>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.is_some() {
        return *cache;
    }
    let entry = keyring::Entry::new("Lynxi", "passwords").ok()?;
    let key = match entry.get_secret() {
        Ok(k) => Key::try_from(k.as_slice()).ok()?,
        // Seulement si le trousseau répond qu'il n'y a rien : une clé existante ne doit jamais être remplacée.
        Err(keyring::Error::NoEntry) if create => {
            let k = new_key()?;
            entry.set_secret(&k).ok()?;
            (entry.get_secret().ok()? == k).then_some(k)?
        }
        Err(_) => return None,
    };
    *cache = Some(key);
    *cache
}

#[cfg(not(test))]
fn from_file(create: bool) -> Option<Key> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = crate::base_dir().join("passwords.key");
    match std::fs::read(&path) {
        Ok(k) => Key::try_from(k.as_slice()).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && create => {
            let k = new_key()?;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).ok()?;
            f.write_all(&k).and_then(|_| f.sync_all()).ok()?;
            Some(k)
        }
        Err(_) => None,
    }
}

// Tests : pas de trousseau, et rien d'écrit dans le vrai profil.
#[cfg(test)]
fn from_keyring(_: bool) -> Option<Key> {
    None
}
#[cfg(test)]
fn from_file(create: bool) -> Option<Key> {
    static K: Mutex<Option<Key>> = Mutex::new(None);
    let mut k = K.lock().unwrap();
    if k.is_none() && create {
        *k = new_key();
    }
    *k
}

pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    let (place, key) = from_keyring(true).map(|k| (KEYRING, k)).or_else(|| from_file(true).map(|k| (FILE, k)))?;
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut nonce).ok()?;
    let mut out = MAGIC.to_vec();
    out.push(place);
    out.extend(nonce);
    out.extend(Aes256Gcm::new(&key.into()).encrypt(Nonce::from_slice(&nonce), data).ok()?);
    Some(out)
}

pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    let rest = data.strip_prefix(MAGIC)?;
    let (place, rest) = rest.split_first()?;
    if rest.len() < 12 {
        return None;
    }
    let key = match *place {
        KEYRING => {
            let k = from_keyring(false);
            LOCKED.store(k.is_none(), Ordering::Relaxed);
            k?
        }
        FILE => from_file(false)?,
        _ => return None,
    };
    let (nonce, text) = rest.split_at(12);
    Aes256Gcm::new(&key.into()).decrypt(Nonce::from_slice(nonce), text).ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn aller_retour() {
        let secret = b"{\"password\":\"tr\xc3\xa8s secret\"}";
        let a = super::protect(secret).unwrap();
        let b = super::protect(secret).unwrap();
        assert_ne!(a, b, "le nonce doit changer");
        assert!(!a.windows(6).any(|w| w == b"secret"), "le texte ne doit pas être lisible");
        assert_eq!(super::unprotect(&a).as_deref(), Some(&secret[..]));
        // Un seul octet changé, ou des données en clair : refusé.
        let mut bad = a.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert_eq!(super::unprotect(&bad), None);
        assert_eq!(super::unprotect(secret), None);
        assert_eq!(super::unprotect(b"LXS1"), None);
    }
}
