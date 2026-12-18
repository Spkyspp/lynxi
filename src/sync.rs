// Synchronisation des favoris et des mots de passe entre plusieurs PC, sans serveur :
// un fichier chiffré (AES-256-GCM, clé tirée d'une phrase secrète avec PBKDF2) est déposé
// dans un dossier que tu synchronises toi-même (OneDrive, Google Drive, Dropbox, Syncthing, clé USB…).
// Personne d'autre que toi ne peut le lire : la phrase secrète ne quitte jamais ton PC.

use crate::passwords::{Login, Removed, Vault};
use crate::store::{now, Bookmark, Store};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MAGIC: &[u8; 8] = b"RFSYNC01";
const FILE: &str = "lynxi-sync.bin";
/// Tours de PBKDF2-HMAC-SHA256 (recommandation OWASP).
const ROUNDS: u32 = 600_000;
/// Les suppressions sont oubliées au bout de 180 jours.
const TOMB_DAYS: u64 = 180;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Payload {
    pub bookmarks: Vec<Bookmark>,
    pub removed_bookmarks: Vec<(String, u64)>,
    pub logins: Vec<Login>,
    pub removed_logins: Vec<Removed>,
    pub updated: u64,
}

/// Clé dérivée gardée en mémoire (la dérivation prend environ une demi-seconde).
static KEY: Mutex<Option<([u8; 16], String, [u8; 32])>> = Mutex::new(None);

fn derive(pass: &str, salt: &[u8; 16], rounds: u32) -> [u8; 32] {
    let mut cached = KEY.lock().unwrap();
    if let Some((s, p, k)) = cached.as_ref() {
        if s == salt && p == pass {
            return *k;
        }
    }
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pass.as_bytes(), salt, rounds, &mut key);
    *cached = Some((*salt, pass.to_string(), key));
    key
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("générateur aléatoire indisponible");
    b
}

pub fn encrypt(payload: &Payload, pass: &str, salt: [u8; 16], rounds: u32) -> Vec<u8> {
    let key = derive(pass, &salt, rounds);
    let nonce: [u8; 12] = random();
    let plain = serde_json::to_vec(payload).unwrap_or_default();
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), plain.as_ref()).expect("chiffrement");
    let mut out = Vec::with_capacity(8 + 4 + 16 + 12 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&rounds.to_le_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

/// Déchiffre le fichier. Renvoie aussi son sel et son nombre de tours, à réutiliser à l'écriture.
pub fn decrypt(data: &[u8], pass: &str) -> Result<(Payload, [u8; 16], u32), String> {
    if data.len() < 40 || &data[..8] != MAGIC {
        return Err("fichier de synchronisation invalide".into());
    }
    let rounds = u32::from_le_bytes(data[8..12].try_into().unwrap());
    // Un fichier abîmé ou piégé pourrait demander des milliards de tours et bloquer Lynxi.
    if rounds == 0 || rounds > 10_000_000 {
        return Err("fichier de synchronisation invalide".into());
    }
    let salt: [u8; 16] = data[12..28].try_into().unwrap();
    let nonce = &data[28..40];
    let key = derive(pass, &salt, rounds);
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), &data[40..])
        .map_err(|_| "phrase secrète incorrecte".to_string())?;
    let payload = serde_json::from_slice(&plain).map_err(|_| "contenu illisible".to_string())?;
    Ok((payload, salt, rounds))
}

/// Fusionne deux états : le plus récent gagne, les suppressions sont respectées.
pub fn merge(a: &Payload, b: &Payload) -> Payload {
    let cutoff = now().saturating_sub(TOMB_DAYS * 86_400);

    let mut rm_bm: HashMap<&str, u64> = HashMap::new();
    for (url, t) in a.removed_bookmarks.iter().chain(&b.removed_bookmarks) {
        let e = rm_bm.entry(url).or_insert(0);
        *e = (*e).max(*t);
    }
    let mut bms: Vec<Bookmark> = Vec::new();
    for bm in a.bookmarks.iter().chain(&b.bookmarks) {
        if rm_bm.get(bm.url.as_str()).map(|t| *t >= bm.time).unwrap_or(false) {
            continue;
        }
        match bms.iter_mut().find(|x| x.url == bm.url) {
            Some(x) if bm.time > x.time => *x = bm.clone(),
            Some(_) => {}
            None => bms.push(bm.clone()),
        }
    }
    bms.sort_by(|x, y| y.time.cmp(&x.time));

    let mut rm_lg: HashMap<(&str, &str), u64> = HashMap::new();
    for r in a.removed_logins.iter().chain(&b.removed_logins) {
        let e = rm_lg.entry((&r.origin, &r.username)).or_insert(0);
        *e = (*e).max(r.time);
    }
    let changed = |l: &Login| l.modified.max(l.created);
    let mut logins: Vec<Login> = Vec::new();
    for l in a.logins.iter().chain(&b.logins) {
        if rm_lg.get(&(l.origin.as_str(), l.username.as_str())).map(|t| *t >= changed(l)).unwrap_or(false) {
            continue;
        }
        match logins.iter_mut().find(|x| x.origin == l.origin && x.username == l.username) {
            Some(x) => {
                let used = x.used.max(l.used);
                if changed(l) > changed(x) {
                    *x = l.clone();
                }
                x.used = used;
            }
            None => logins.push(l.clone()),
        }
    }

    Payload {
        bookmarks: bms,
        removed_bookmarks: rm_bm.into_iter().filter(|(_, t)| *t > cutoff).map(|(u, t)| (u.to_string(), t)).collect(),
        logins,
        removed_logins: rm_lg
            .into_iter()
            .filter(|(_, t)| *t > cutoff)
            .map(|((o, u), t)| Removed { origin: o.to_string(), username: u.to_string(), time: t })
            .collect(),
        updated: now(),
    }
}

/// Phrase secrète, chiffrée par Windows dans le profil.
pub fn save_pass(profile: &Path, pass: &str) -> bool {
    match crate::passwords::protect(pass.as_bytes()) {
        Some(b) => std::fs::write(profile.join("sync.bin"), b).is_ok(),
        None => false,
    }
}
pub fn load_pass(profile: &Path) -> Option<String> {
    let b = std::fs::read(profile.join("sync.bin")).ok()?;
    String::from_utf8(crate::passwords::unprotect(&b)?).ok()
}
pub fn forget_pass(profile: &Path) {
    let _ = std::fs::remove_file(profile.join("sync.bin"));
}

pub fn sync_file(dir: &str) -> PathBuf {
    let path = Path::new(dir).join(FILE);
    // Fichier créé sous l'ancien nom (Lynxeye) : on le renomme.
    let old = Path::new(dir).join("lynxeye-sync.bin");
    if !path.exists() && old.exists() {
        let _ = std::fs::rename(&old, &path);
    }
    path
}

/// Synchronise maintenant. Renvoie un résumé (nombre de favoris et de mots de passe).
pub fn run(store: &Arc<Mutex<Store>>, vault: &Arc<Mutex<Vault>>, dir: &str, pass: &str) -> Result<(usize, usize), String> {
    let path = sync_file(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("dossier inaccessible : {e}"))?;
    let (remote, salt, rounds) = match std::fs::read(&path) {
        Ok(data) => decrypt(&data, pass)?,
        Err(_) => (Payload::default(), random(), ROUNDS),
    };
    let local = {
        let st = store.lock().unwrap();
        let v = vault.lock().unwrap();
        Payload {
            bookmarks: st.bookmarks.clone(),
            removed_bookmarks: st.removed_bookmarks.clone(),
            logins: v.logins.clone(),
            removed_logins: v.removed.clone(),
            updated: now(),
        }
    };
    let merged = merge(&local, &remote);
    let counts = (merged.bookmarks.len(), merged.logins.len());

    // Écriture atomique dans le dossier synchronisé.
    // Un fichier créé avec moins de tours (ancienne version) est réécrit avec le nombre actuel.
    let data = encrypt(&merged, pass, salt, rounds.max(ROUNDS));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(|e| format!("écriture impossible : {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("écriture impossible : {e}"))?;

    // Le chiffrement prend du temps : un favori ou un mot de passe ajouté (ou supprimé) pendant ce
    // temps ne doit pas être écrasé. On refusionne donc avec l'état actuel au moment d'appliquer ;
    // la prochaine synchronisation l'enverra dans le fichier.
    let mut st = store.lock().unwrap();
    let mut v = vault.lock().unwrap();
    let current = Payload {
        bookmarks: st.bookmarks.clone(),
        removed_bookmarks: st.removed_bookmarks.clone(),
        logins: v.logins.clone(),
        removed_logins: v.removed.clone(),
        updated: now(),
    };
    let merged = merge(&current, &merged);
    {
        let changed = st.bookmarks.len() != merged.bookmarks.len()
            || st.bookmarks.iter().zip(&merged.bookmarks).any(|(a, b)| a.url != b.url || a.title != b.title);
        if changed || st.removed_bookmarks.len() != merged.removed_bookmarks.len() {
            st.replace_bookmarks(merged.bookmarks, merged.removed_bookmarks);
        }
        st.settings.sync_last = now();
        st.save_settings();
    }
    {
        let same = v.logins.len() == merged.logins.len()
            && merged.logins.iter().all(|m| v.logins.iter().any(|l| l.origin == m.origin && l.username == m.username && l.password == m.password));
        if !same || v.removed.len() != merged.removed_logins.len() {
            v.replace(merged.logins, merged.removed_logins);
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bm(url: &str, time: u64) -> Bookmark {
        Bookmark { url: url.into(), title: url.into(), time, icon: String::new() }
    }
    fn lg(o: &str, u: &str, p: &str, t: u64) -> Login {
        Login { id: 0, origin: o.into(), username: u.into(), password: p.into(), created: t, used: t, modified: t }
    }

    #[test]
    fn chiffrement() {
        let p = Payload { bookmarks: vec![bm("https://a.fr", 1)], ..Default::default() };
        let data = encrypt(&p, "phrase secrète", [7; 16], 1000);
        let (back, salt, rounds) = decrypt(&data, "phrase secrète").unwrap();
        assert_eq!(back.bookmarks[0].url, "https://a.fr");
        assert_eq!((salt, rounds), ([7; 16], 1000));
        assert!(decrypt(&data, "mauvaise").is_err());
    }

    #[test]
    fn fusion() {
        let t = now();
        let a = Payload {
            bookmarks: vec![bm("https://a.fr", t - 100), bm("https://b.fr", t - 100)],
            removed_bookmarks: vec![("https://c.fr".into(), t - 10)],
            logins: vec![lg("https://x.fr", "moi", "ancien", t - 100)],
            ..Default::default()
        };
        let b = Payload {
            bookmarks: vec![bm("https://c.fr", t - 50), bm("https://d.fr", t - 5)],
            removed_bookmarks: vec![("https://b.fr".into(), t - 20)],
            logins: vec![lg("https://x.fr", "moi", "nouveau", t - 1), lg("https://y.fr", "toi", "z", t - 1)],
            removed_logins: vec![Removed { origin: "https://y.fr".into(), username: "toi".into(), time: t - 50 }],
            ..Default::default()
        };
        let m = merge(&a, &b);
        let urls: Vec<_> = m.bookmarks.iter().map(|b| b.url.as_str()).collect();
        assert_eq!(urls, vec!["https://d.fr", "https://a.fr"]); // b et c supprimés
        assert_eq!(m.logins.len(), 2); // y.fr modifié après sa suppression : gardé
        assert_eq!(m.logins.iter().find(|l| l.origin == "https://x.fr").unwrap().password, "nouveau");
    }
}
