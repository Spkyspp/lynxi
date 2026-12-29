// Gestionnaire de mots de passe de Lynxi.
// Les identifiants sont stockés dans passwords.bin, chiffré avec DPAPI : Windows le chiffre avec une clé
// liée à ton compte Windows, donc seul ton compte sur ce PC peut le lire.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
pub struct Login {
    pub id: u64,
    /// Origine du site, par exemple « https://accounts.google.com ».
    pub origin: String,
    pub username: String,
    pub password: String,
    pub created: u64,
    pub used: u64,
    /// Dernière modification (pour la synchronisation).
    #[serde(default)]
    pub modified: u64,
    /// Secret des codes de validation en deux étapes (base32 ou adresse otpauth://), vide si aucun.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub totp: String,
}

/// Identifiant supprimé (pour que la suppression soit aussi synchronisée).
#[derive(Serialize, Deserialize, Clone)]
pub struct Removed {
    pub origin: String,
    pub username: String,
    pub time: u64,
}

#[derive(Serialize, Deserialize, Default)]
struct VaultFile {
    logins: Vec<Login>,
    #[serde(default)]
    removed: Vec<Removed>,
}

pub struct Vault {
    path: PathBuf,
    pub logins: Vec<Login>,
    pub removed: Vec<Removed>,
    next_id: u64,
    /// Trousseau fermé (Mac, Linux) : le fichier est intact, il ne faut surtout pas l'écraser.
    locked: bool,
}

/// Origine (schéma + hôte + port) d'une adresse.
pub fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let auth = rest.split(['/', '?', '#']).next()?;
    let auth = auth.rsplit_once('@').map(|(_, h)| h).unwrap_or(auth);
    if auth.is_empty() {
        return None;
    }
    Some(format!("{scheme}://{}", auth.to_ascii_lowercase()))
}

/// Le trousseau du système a-t-il refusé de donner la clé ? (Windows n'en a pas besoin.)
fn keyring_locked() -> bool {
    #[cfg(not(windows))]
    return crate::secrets::locked();
    #[cfg(windows)]
    false
}

impl Vault {
    pub fn open(dir: PathBuf) -> Self {
        let path = dir.join("passwords.bin");
        let mut locked = false;
        let file: VaultFile = match crate::store::read_data(&path) {
            None => VaultFile::default(),
            Some(b) => match unprotect(&b).and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(f) => f,
                // Impossible à déchiffrer (autre compte Windows, fichier abîmé…) : on le garde de côté.
                None => {
                    locked = keyring_locked();
                    if !locked {
                        crate::store::keep_broken(&path);
                    }
                    VaultFile::default()
                }
            },
        };
        let next_id = file.logins.iter().map(|l| l.id).max().unwrap_or(0) + 1;
        Vault { path, logins: file.logins, removed: file.removed, next_id, locked }
    }

    pub fn save(&self) {
        if self.locked {
            return;
        }
        let file = VaultFile { logins: self.logins.clone(), removed: self.removed.clone() };
        if let Some(data) = serde_json::to_vec(&file).ok().and_then(|j| protect(&j)) {
            let _ = crate::store::write_atomic(&self.path, &data);
        }
    }

    /// Identifiants d'un site, le plus récemment utilisé en premier.
    pub fn for_origin(&self, origin: &str) -> Vec<&Login> {
        let mut v: Vec<&Login> = self.logins.iter().filter(|l| l.origin == origin).collect();
        v.sort_by(|a, b| b.used.cmp(&a.used));
        v
    }

    pub fn find(&self, origin: &str, username: &str) -> Option<&Login> {
        self.logins.iter().find(|l| l.origin == origin && l.username == username)
    }

    /// Ajoute ou met à jour un identifiant.
    pub fn upsert(&mut self, origin: &str, username: &str, password: &str) {
        let now = crate::store::now();
        if let Some(l) = self.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
            if l.password != password {
                l.modified = now;
            }
            l.password = password.to_string();
            l.used = now;
        } else {
            self.logins.push(Login {
                id: self.next_id,
                origin: origin.to_string(),
                username: username.to_string(),
                password: password.to_string(),
                created: now,
                used: now,
                modified: now,
                totp: String::new(),
            });
            self.next_id += 1;
        }
        self.save();
    }

    pub fn touch(&mut self, id: u64) {
        if let Some(l) = self.logins.iter_mut().find(|l| l.id == id) {
            l.used = crate::store::now();
            self.save();
        }
    }

    pub fn update(&mut self, id: u64, origin: &str, username: &str, password: &str, totp: &str) -> bool {
        let totp = totp.trim();
        if !totp.is_empty() && crate::totp::parse(totp).is_none() {
            return false;
        }
        let Some(origin) = origin_of(origin).or_else(|| origin_of(&format!("https://{origin}"))) else { return false };
        // Même site et même nom qu'un autre identifiant : celui qu'on modifie le remplace (jamais deux fois le même).
        if self.logins.iter().any(|l| l.id == id) {
            self.logins.retain(|l| l.id == id || l.origin != origin || l.username != username);
        }
        match self.logins.iter_mut().find(|l| l.id == id) {
            Some(l) => {
                if l.origin != origin || l.username != username {
                    let time = crate::store::now();
                    self.removed.push(Removed { origin: l.origin.clone(), username: l.username.clone(), time });
                }
                l.origin = origin;
                l.username = username.to_string();
                l.password = password.to_string();
                l.totp = totp.to_string();
                l.modified = crate::store::now();
            }
            None => {
                self.upsert(&origin, username, password);
                if let Some(l) = self.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
                    l.totp = totp.to_string();
                }
                self.save();
                return true;
            }
        }
        self.save();
        true
    }

    pub fn remove(&mut self, id: u64) {
        if let Some(l) = self.logins.iter().find(|l| l.id == id) {
            self.removed.push(Removed { origin: l.origin.clone(), username: l.username.clone(), time: crate::store::now() });
        }
        self.logins.retain(|l| l.id != id);
        self.save();
    }

    /// Remplace les identifiants (après une synchronisation).
    /// Un identifiant déjà connu (même site, même nom) garde son numéro : la page Mots de passe et le
    /// bilan de sécurité ouverts pendant la synchronisation continuent de viser le bon compte.
    pub fn replace(&mut self, mut logins: Vec<Login>, removed: Vec<Removed>) {
        let mut known: std::collections::HashMap<(String, String), u64> =
            self.logins.iter().map(|l| ((l.origin.clone(), l.username.clone()), l.id)).collect();
        for l in &mut logins {
            match known.remove(&(l.origin.clone(), l.username.clone())) {
                Some(id) => l.id = id,
                None => {
                    l.id = self.next_id;
                    self.next_id += 1;
                }
            }
        }
        self.logins = logins;
        self.removed = removed;
        self.save();
    }

    /// Importe un fichier CSV exporté par Chrome, Edge, Firefox, Brave, Opera…
    /// Renvoie le nombre d'identifiants ajoutés ou mis à jour.
    pub fn import_csv(&mut self, text: &str) -> usize {
        let rows = parse_csv(text);
        let Some(header) = rows.first() else { return 0 };
        let col = |names: &[&str]| header.iter().position(|h| names.contains(&h.trim().to_lowercase().as_str()));
        let (Some(cu), Some(cn), Some(cp)) = (
            col(&["url", "origin", "login_uri", "website", "site"]),
            col(&["username", "login", "login_username", "user", "email"]),
            col(&["password", "login_password"]),
        ) else {
            return 0;
        };
        // Bitwarden : « login_totp » ; 1Password, KeePass… : « totp », « otpauth », « otp ».
        let ct = col(&["totp", "login_totp", "otpauth", "otp", "one-time password"]);
        let mut count = 0;
        let now = crate::store::now();
        for row in rows.iter().skip(1) {
            let get = |i: usize| row.get(i).map(|s| s.trim()).unwrap_or("");
            // Bitwarden garde parfois l'adresse sans « https:// », ou plusieurs adresses séparées par des virgules.
            let site = get(cu).split(",http").next().unwrap_or("");
            let origin = if site.contains("://") || site.is_empty() { origin_of(site) } else { origin_of(&format!("https://{site}")) };
            let (Some(origin), pass) = (origin, get(cp)) else { continue };
            if pass.is_empty() {
                continue;
            }
            let user = get(cn);
            let totp = ct.map(get).filter(|t| crate::totp::parse(t).is_some()).unwrap_or("").to_string();
            if let Some(l) = self.logins.iter_mut().find(|l| l.origin == origin && l.username == user) {
                if l.password != pass || (!totp.is_empty() && l.totp != totp) {
                    l.modified = now;
                }
                l.password = pass.to_string();
                if !totp.is_empty() {
                    l.totp = totp;
                }
            } else {
                self.logins.push(Login {
                    id: self.next_id,
                    origin,
                    username: user.to_string(),
                    password: pass.to_string(),
                    created: now,
                    used: 0,
                    modified: now,
                    totp,
                });
                self.next_id += 1;
            }
            count += 1;
        }
        self.save();
        count
    }

    /// Export au format CSV (compatible Chrome, Edge et Firefox).
    pub fn export_csv(&self) -> String {
        let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("name,url,username,password,totp\n");
        for l in &self.logins {
            let name = l.origin.split("://").nth(1).unwrap_or(&l.origin);
            out.push_str(&format!("{},{},{},{},{}\n", q(name), q(&l.origin), q(&l.username), q(&l.password), q(&l.totp)));
        }
        out
    }
}

/// Lecteur CSV simple (guillemets, virgules et retours à la ligne dans les champs).
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
        } else {
            match c {
                '"' => quoted = true,
                ',' => row.push(std::mem::take(&mut field)),
                '\r' => {}
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    if row.iter().any(|f| !f.is_empty()) {
                        rows.push(std::mem::take(&mut row));
                    } else {
                        row.clear();
                    }
                }
                _ => field.push(c),
            }
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.is_empty()) {
        rows.push(row);
    }
    rows
}

// ---------- Chiffrement ----------

#[cfg(windows)]
fn dpapi(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if encrypt {
            CryptProtectData(&input, windows_core::w!("Lynxi"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)
        };
        if ok.is_err() || output.pbData.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData as _)));
        Some(out)
    }
}

#[cfg(windows)]
pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, true)
}
#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, false)
}

#[cfg(not(windows))]
pub use crate::secrets::{protect, unprotect};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modification_sans_doublon() {
        let dir = std::env::temp_dir().join(format!("lynxi-vault-dup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut v = Vault::open(dir.clone());
        v.upsert("https://a.fr", "x", "1");
        v.upsert("https://a.fr", "y", "2");
        let id = v.find("https://a.fr", "y").unwrap().id;
        assert!(v.update(id, "https://a.fr", "x", "3", ""));
        assert_eq!(v.logins.len(), 1);
        assert_eq!(v.logins[0].password, "3");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn coffre() {
        assert_eq!(origin_of("https://Accounts.Google.com/signin?x"), Some("https://accounts.google.com".into()));
        assert_eq!(origin_of("ftp://x"), None);
        let dir = std::env::temp_dir().join(format!("lynxi-pw-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut v = Vault::open(dir.clone());
        v.upsert("https://a.fr", "moi", "secret");
        v.upsert("https://a.fr", "moi", "nouveau");
        assert_eq!(v.logins.len(), 1);
        let csv = "url,username,password,httpRealm\n\"https://b.fr/login\",\"toi\",\"p,\"\"q\"\"\",\n";
        assert_eq!(v.import_csv(csv), 1);
        assert_eq!(v.find("https://b.fr", "toi").unwrap().password, "p,\"q\"");
        // Bitwarden : adresse sans « https:// ».
        let csv = "name,login_uri,login_username,login_password\nx,c.fr,toi,abc\ny,,toi,abc\nz,androidapp://com.x,toi,abc\n";
        assert_eq!(v.import_csv(csv), 1);
        assert_eq!(v.find("https://c.fr", "toi").unwrap().password, "abc");
        let gone = v.find("https://c.fr", "toi").unwrap().id;
        v.logins.retain(|l| l.id != gone);
        v.save();
        let v2 = Vault::open(dir.clone());
        assert_eq!(v2.logins.len(), 2);
        assert!(v2.export_csv().contains("\"nouveau\""));
        // Après une synchronisation, un compte déjà connu garde son numéro.
        let mut v = v2;
        let id_a = v.find("https://a.fr", "moi").unwrap().id;
        let mut synced = v.logins.clone();
        synced.reverse();
        synced.push(Login { id: 0, origin: "https://c.fr".into(), username: "lui".into(), password: "x".into(), created: 1, used: 1, modified: 1, totp: String::new() });
        v.replace(synced, Vec::new());
        assert_eq!(v.find("https://a.fr", "moi").unwrap().id, id_a);
        let mut ids: Vec<u64> = v.logins.iter().map(|l| l.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}
