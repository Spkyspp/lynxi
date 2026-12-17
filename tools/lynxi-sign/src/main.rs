//! Outil du mainteneur : crée la clé de signature des mises à jour et signe `Lynxi-Setup.exe`.
//!
//! La clé privée est enregistrée chiffrée par un mot de passe (PBKDF2-SHA256 + AES-256-GCM) sur le
//! PC du mainteneur, jamais sur GitHub. Lynxi n'installe une mise à jour que si
//! `Lynxi-Setup.exe.sig` est une signature valide de cette clé.
//!
//! Double-clic sur `lynxi-sign.exe` : crée la clé la première fois, puis signe
//! `Téléchargements\Lynxi-Setup.exe` les fois suivantes (on peut aussi glisser l'installateur
//! sur `lynxi-sign.exe`). En ligne de commande :
//!
//!   lynxi-sign creer-cle [fichier-cle]
//!   lynxi-sign signer [Lynxi-Setup.exe] [version]
//!   lynxi-sign cle-publique [fichier-cle]

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

const MAGIC: &str = "lynxi-update-key-v1";
const ROUNDS: u32 = 600_000;

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default()
}

fn default_key() -> PathBuf {
    home().join("Lynxi-cle-privee.key")
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Même texte que `signed_message` dans `src/update.rs` de Lynxi.
fn signed_message(version: &str, sha256_hex: &str) -> String {
    format!("lynxi-update-v1\nversion={version}\nsha256={}\n", sha256_hex.to_ascii_lowercase())
}

/// « v0.15.0 » ou « 0.15 » → « 0.15.0 » (même règle que Lynxi).
fn normalize_version(v: &str) -> Option<String> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split(['-', '+', ' ']).next()?;
    let mut it = v.split('.').map(|p| p.parse::<u32>().ok());
    let major = it.next()??;
    let minor = it.next().flatten().unwrap_or(0);
    let patch = it.next().flatten().unwrap_or(0);
    Some(format!("{major}.{minor}.{patch}"))
}

fn derive(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, ROUNDS, &mut k);
    k
}

fn encrypt_key(seed: &[u8; 32], password: &str) -> String {
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    getrandom::getrandom(&mut salt).expect("random");
    getrandom::getrandom(&mut nonce).expect("random");
    let cipher = Aes256Gcm::new_from_slice(&derive(password, &salt)).unwrap();
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), seed.as_slice()).expect("chiffrement");
    format!("{MAGIC}\n{}\n{}\n{}\n", hex(&salt), hex(&nonce), hex(&ct))
}

fn decrypt_key(text: &str, password: &str) -> Result<SigningKey, String> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let [magic, salt, nonce, ct] = lines[..] else { return Err("fichier de clé illisible".into()) };
    if magic != MAGIC {
        return Err("ce fichier n'est pas une clé Lynxi".into());
    }
    let (Some(salt), Some(nonce), Some(ct)) = (unhex(salt), unhex(nonce), unhex(ct)) else {
        return Err("fichier de clé abîmé".into());
    };
    if nonce.len() != 12 {
        return Err("fichier de clé abîmé".into());
    }
    let cipher = Aes256Gcm::new_from_slice(&derive(password, &salt)).unwrap();
    let seed = cipher.decrypt(Nonce::from_slice(&nonce), ct.as_slice()).map_err(|_| "mot de passe incorrect".to_string())?;
    let seed: [u8; 32] = seed.try_into().map_err(|_| "fichier de clé abîmé".to_string())?;
    Ok(SigningKey::from_bytes(&seed))
}

fn ask(prompt: &str) -> String {
    print!("{prompt}");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    s.trim().to_string()
}

fn password(prompt: &str) -> String {
    rpassword::prompt_password(prompt).unwrap_or_default()
}

fn load_key(path: &Path) -> Result<SigningKey, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("impossible de lire {} : {e}", path.display()))?;
    decrypt_key(&text, &password("Mot de passe de la clé : "))
}

fn create_key(path: &Path) -> Result<(), String> {
    if path.exists() {
        return Err(format!(
            "une clé existe déjà dans {}. Elle n'a pas été remplacée : si tu la perds, les Lynxi déjà installés ne pourront plus se mettre à jour.",
            path.display()
        ));
    }
    println!("Choisis un mot de passe pour protéger la clé (au moins 12 caractères).");
    println!("Il ne s'affiche pas quand tu tapes, c'est normal.");
    let p1 = password("Mot de passe : ");
    if p1.chars().count() < 12 {
        return Err("mot de passe trop court (12 caractères minimum)".into());
    }
    if password("Encore une fois : ") != p1 {
        return Err("les deux mots de passe sont différents".into());
    }
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed).map_err(|e| e.to_string())?;
    let key = SigningKey::from_bytes(&seed);
    std::fs::write(path, encrypt_key(&seed, &p1)).map_err(|e| format!("impossible d'écrire {} : {e}", path.display()))?;
    println!();
    println!("Clé privée enregistrée dans : {}", path.display());
    println!("Fais-en une copie sur une clé USB et note le mot de passe quelque part de sûr.");
    println!("Ne la mets jamais sur GitHub, dans un mail ou dans un chat.");
    println!();
    println!("Clé PUBLIQUE (à envoyer, ce n'est pas un secret) :");
    println!("{}", hex(key.verifying_key().as_bytes()));
    Ok(())
}

/// « ProductVersion » écrit dans les informations de version de l'installateur (installer/lynxi.nsi).
fn exe_version(bytes: &[u8]) -> Option<String> {
    let key: Vec<u8> = "ProductVersion\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let start = bytes.windows(key.len()).position(|w| w == key.as_slice())? + key.len();
    let mut units = bytes[start..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).skip_while(|&u| u == 0);
    let text: String = char::decode_utf16(units.by_ref().take_while(|&u| u != 0).take(40)).collect::<Result<_, _>>().ok()?;
    normalize_version(&text)
}

fn sign(file: &Path, version: Option<&str>, key_path: &Path) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| format!("impossible de lire {} : {e}", file.display()))?;
    let sha = hex(&Sha256::digest(&bytes));
    let version = match version {
        Some(v) => v.to_string(),
        None => {
            let def = exe_version(&bytes).unwrap_or_default();
            let v = ask(&format!("Numéro de cette version : {def}\nAppuie sur Entrée si c'est bon (sinon tape le bon numéro) : "));
            if v.is_empty() { def } else { v }
        }
    };
    let version = normalize_version(&version).ok_or("numéro de version invalide")?;
    println!("Fichier : {}", file.display());
    println!("Version : {version}");
    println!("SHA-256 : {sha}");
    let key = load_key(key_path)?;
    let msg = signed_message(&version, &sha);
    let sig = key.sign(msg.as_bytes());
    key.verifying_key().verify_strict(msg.as_bytes(), &sig).map_err(|e| e.to_string())?;
    let mut out = file.as_os_str().to_owned();
    out.push(".sig");
    let out = PathBuf::from(out);
    std::fs::write(&out, format!("{}\n", hex(&sig.to_bytes()))).map_err(|e| e.to_string())?;
    println!();
    println!("C'est signé ! Fichier créé : {}", out.display());
    println!("Ajoute ce fichier au brouillon de la version sur GitHub (Edit, puis glisser le fichier).");
    Ok(())
}

/// Chemin tapé ou glissé dans la fenêtre (Windows l'entoure parfois de guillemets).
fn clean_path(s: &str) -> PathBuf {
    PathBuf::from(s.trim().trim_matches('"'))
}

/// Double-clic (ou installateur glissé sur l'outil) : créer la clé, ou signer.
fn interactive(file: Option<&str>) -> Result<(), String> {
    let key = default_key();
    if !key.exists() {
        println!("Création de ta clé de signature des mises à jour de Lynxi.");
        println!();
        return create_key(&key);
    }
    let mut file = file.map(clean_path).unwrap_or_else(|| home().join("Downloads").join("Lynxi-Setup.exe"));
    if !file.exists() {
        println!("Je ne trouve pas {}.", file.display());
        file = clean_path(&ask("Glisse Lynxi-Setup.exe dans cette fenêtre puis appuie sur Entrée : "));
    }
    sign(&file, None, &key)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);
    let mut pause = false;
    let res = match arg(0) {
        Some("creer-cle") => create_key(&arg(1).map(PathBuf::from).unwrap_or_else(default_key)),
        Some("signer") => {
            let file = arg(1).map(clean_path).unwrap_or_else(|| home().join("Downloads").join("Lynxi-Setup.exe"));
            sign(&file, arg(2), &default_key())
        }
        Some("cle-publique") => load_key(&arg(1).map(PathBuf::from).unwrap_or_else(default_key))
            .map(|k| println!("{}", hex(k.verifying_key().as_bytes()))),
        file => {
            pause = true;
            interactive(file)
        }
    };
    if let Err(e) = &res {
        eprintln!();
        eprintln!("Erreur : {e}");
    }
    if pause {
        println!();
        ask("Appuie sur Entrée pour fermer.");
    }
    if res.is_err() {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cle_chiffree() {
        let seed = [7u8; 32];
        let f = encrypt_key(&seed, "un mot de passe long");
        assert_eq!(decrypt_key(&f, "un mot de passe long").unwrap().to_bytes(), seed);
        assert!(decrypt_key(&f, "mauvais").is_err());
    }

    #[test]
    fn version_de_l_installateur() {
        let mut exe = b"MZ....".to_vec();
        for t in ["ProductVersion\0\0", "0.15.2\0"] {
            exe.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
        }
        assert_eq!(exe_version(&exe).as_deref(), Some("0.15.2"));
        assert_eq!(exe_version(b"MZ rien"), None);
    }

    #[test]
    fn versions() {
        assert_eq!(normalize_version("v0.15").as_deref(), Some("0.15.0"));
        assert_eq!(normalize_version("0.15.2-beta").as_deref(), Some("0.15.2"));
        assert_eq!(normalize_version("abc"), None);
    }

    #[test]
    fn meme_signature_que_lynxi() {
        // Doit rester identique au vecteur de test de src/update.rs.
        let key = SigningKey::from_bytes(&[7u8; 32]);
        assert_eq!(hex(key.verifying_key().as_bytes()), "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c");
        let sig = key.sign(signed_message("0.15.0", &"ab".repeat(32)).as_bytes());
        assert_eq!(hex(&sig.to_bytes()), "f37cbdb46048bb603a9bcce1590f5e14cb1de5d5a2aaeb897034660a5e3e3542b429646a3e4f6c15bd1794357f358593c53469d4493ddc8bf39a1c995a011f05");
    }
}
