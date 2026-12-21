// Import des connexions aux sites (cookies) depuis un autre navigateur installé sur ce PC,
// pour ne pas avoir à se reconnecter partout.
//
// Sécurité :
// - seulement sur demande, depuis les Paramètres (page interne protégée par jeton), et l'utilisateur
//   choisit les sites un par un avant l'import ;
// - seulement depuis le profil Windows de l'utilisateur : les cookies de Chrome / Edge / Brave…
//   sont déchiffrés avec DPAPI, qui ne marche que pour la session Windows qui les a chiffrés.
//   Les cookies protégés par le « chiffrement lié à l'application » (v20, Chrome depuis la 127)
//   ne sont PAS contournés (il faudrait les droits administrateur ou s'injecter dans Chrome,
//   comme le font les logiciels espions) : ils sont comptés et l'utilisateur est prévenu ;
// - la base est copiée dans un dossier temporaire au nom aléatoire (créé neuf, jamais réutilisé),
//   puis écrasée par des zéros et supprimée, même en cas d'erreur ;
// - chaque cookie est vérifié (date, domaine, chemin, caractères, préfixes __Host- / __Secure-,
//   empreinte SHA-256 du domaine pour les bases Chromium récentes) avant d'être ajouté ;
// - les valeurs ne sont jamais écrites dans un journal, jamais synchronisées, et sont effacées
//   de la mémoire après usage ; les cookies vont dans le profil principal de Lynxi (jamais dans
//   les fenêtres privées ni les conteneurs).

use crate::importer::{is_firefox, profile_dir, source};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Résultat du dernier import, quand Lynxi a fini d'ajouter les cookies (lu par la page Paramètres).
pub static STATUS: std::sync::Mutex<Option<serde_json::Value>> = std::sync::Mutex::new(None);

/// Nombre maximal de cookies lus (Chrome en garde environ 3 300, Firefox un peu plus).
const MAX_COOKIES: usize = 10_000;

/// Un cookie prêt à être ajouté à WebView2.
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// Avec un point devant pour un cookie de domaine (« .exemple.fr »), sans pour un cookie d'hôte.
    pub domain: String,
    pub path: String,
    /// Expiration (secondes depuis 1970), ou None pour un cookie de session.
    pub expires: Option<f64>,
    pub secure: bool,
    pub http_only: bool,
    /// 0 = None, 1 = Lax, 2 = Strict.
    pub same_site: u8,
}

impl Cookie {
    /// Domaine principal (« google.com » pour « .accounts.google.com »), pour choisir les sites.
    pub fn site(&self) -> String {
        crate::adblock::base_domain(self.domain.trim_start_matches('.')).to_string()
    }
}

/// La valeur (le « jeton » de connexion) est effacée de la mémoire quand le cookie est libéré.
impl Drop for Cookie {
    fn drop(&mut self) {
        wipe_string(&mut self.value);
    }
}

fn wipe_string(s: &mut String) {
    // Des zéros restent de l'UTF-8 valide.
    unsafe { s.as_bytes_mut().fill(0) };
    std::hint::black_box(&s);
}

/// Pourquoi l'import n'a pas pu se faire.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// Navigateur introuvable sur ce PC.
    NotFound,
    /// Le navigateur est ouvert (sa base de cookies est verrouillée).
    Open(String),
    /// La clé du navigateur n'a pas pu être déchiffrée (autre session Windows…).
    NoKey(String),
    /// Seulement sous Windows.
    Unsupported,
    Other(String),
}

impl Fail {
    pub fn message(&self, lang: &str) -> String {
        let t = |s: &str, a: &[&str]| crate::i18n::tr(lang, s, a);
        match self {
            Fail::NotFound => t("Aucun cookie trouvé pour ce navigateur.", &[]),
            Fail::Open(b) => t("Ferme {0} (toutes ses fenêtres, et l'icône près de l'horloge s'il y en a une), puis réessaie.", &[b]),
            Fail::NoKey(b) => t("Impossible de lire la clé de {0} : ses cookies ne peuvent être lus que par la session Windows qui les a créés.", &[b]),
            Fail::Unsupported => t("L'import des connexions n'est disponible que sous Windows.", &[]),
            Fail::Other(e) => crate::errors::friendly(lang, e),
        }
    }
}

/// Résultat d'une lecture.
pub struct Read {
    pub cookies: Vec<Cookie>,
    /// Cookies protégés par le chiffrement lié à l'application (non importables).
    pub protected: usize,
    /// Cookies écartés (expirés, invalides, illisibles).
    pub skipped: usize,
}

/// Sites trouvés (domaine principal, nombre de cookies), les plus fournis d'abord.
pub fn sites(read: &Read) -> Vec<(String, usize)> {
    let mut map: BTreeMap<String, usize> = BTreeMap::new();
    for c in &read.cookies {
        *map.entry(c.site()).or_default() += 1;
    }
    let mut v: Vec<_> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

fn browser_name(id: &str) -> String {
    source(id).map(|s| s.1.to_string()).unwrap_or_else(|| id.to_string())
}

/// Lit les cookies d'un navigateur. Avec `only`, garde seulement ces sites (domaines principaux).
pub fn read(id: &str, only: Option<&HashSet<String>>) -> Result<Read, Fail> {
    if !cfg!(windows) && !cfg!(test) {
        return Err(Fail::Unsupported);
    }
    let dir = profile_dir(id).ok_or(Fail::NotFound)?;
    let name = browser_name(id);
    let mut out = if is_firefox(id) {
        let db = dir.join("cookies.sqlite");
        if !db.exists() {
            return Err(Fail::NotFound);
        }
        let copy = TempCopy::new(&db).map_err(|e| busy_or(e, &name))?;
        let conn = copy.open().map_err(Fail::Other)?;
        firefox_cookies(&conn)
    } else {
        let db = [dir.join("Network").join("Cookies"), dir.join("Cookies")].into_iter().find(|p| p.exists()).ok_or(Fail::NotFound)?;
        let mut key = chromium_key(&dir).ok_or_else(|| Fail::NoKey(name.clone()))?;
        let copy = TempCopy::new(&db).map_err(|e| busy_or(e, &name));
        let res = copy.and_then(|c| c.open().map_err(Fail::Other).map(|conn| chromium_cookies(&conn, &key)));
        key.fill(0);
        res?
    };
    if let Some(only) = only {
        out.cookies.retain(|c| only.contains(&c.site()));
    }
    Ok(out)
}

/// Une base verrouillée veut dire que le navigateur est ouvert.
fn busy_or(e: std::io::Error, browser: &str) -> Fail {
    // 32 : ERROR_SHARING_VIOLATION, 33 : ERROR_LOCK_VIOLATION.
    if matches!(e.raw_os_error(), Some(32) | Some(33)) {
        Fail::Open(browser.to_string())
    } else {
        Fail::Other(e.to_string())
    }
}

// ---------- Copie temporaire ----------

/// Copie d'une base SQLite (et de ses fichiers -wal / -shm) dans un dossier temporaire neuf au nom
/// aléatoire. Quand la copie est libérée, ses fichiers sont écrasés par des zéros puis supprimés.
pub(crate) struct TempCopy {
    dir: PathBuf,
    db: PathBuf,
}

impl TempCopy {
    pub(crate) fn new(db: &Path) -> std::io::Result<TempCopy> {
        let mut r = [0u8; 16];
        getrandom::getrandom(&mut r).map_err(|e| std::io::Error::other(e.to_string()))?;
        let rand: String = r.iter().map(|b| format!("{b:02x}")).collect();
        let dir = std::env::temp_dir().join(format!("lynxi-ck-{rand}"));
        // create_dir (et pas create_dir_all) : échoue si le dossier existe déjà (jamais un dossier
        // préparé par quelqu'un d'autre).
        std::fs::create_dir(&dir)?;
        let copy = TempCopy { db: dir.join("db.sqlite"), dir };
        std::fs::copy(db, &copy.db)?;
        for ext in ["-wal", "-shm"] {
            let side = PathBuf::from(format!("{}{ext}", db.display()));
            if side.exists() {
                std::fs::copy(&side, PathBuf::from(format!("{}{ext}", copy.db.display())))?;
            }
        }
        Ok(copy)
    }

    pub(crate) fn open(&self) -> Result<rusqlite::Connection, String> {
        rusqlite::Connection::open(&self.db).map_err(|e| e.to_string())
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        if let Ok(list) = std::fs::read_dir(&self.dir) {
            for f in list.flatten() {
                if let Ok(meta) = f.metadata() {
                    if meta.is_file() {
                        if let Ok(mut file) = std::fs::OpenOptions::new().write(true).open(f.path()) {
                            use std::io::Write;
                            let zeros = vec![0u8; 64 * 1024];
                            let mut left = meta.len();
                            while left > 0 {
                                let n = left.min(zeros.len() as u64) as usize;
                                if file.write_all(&zeros[..n]).is_err() {
                                    break;
                                }
                                left -= n as u64;
                            }
                            let _ = file.sync_all();
                        }
                    }
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ---------- Chromium (Chrome, Edge, Brave, Opera, Vivaldi…) ----------

/// Clé AES des cookies : « os_crypt.encrypted_key » du fichier Local State, chiffrée avec DPAPI.
fn chromium_key(profile: &Path) -> Option<Vec<u8>> {
    let state = [profile.join("Local State"), profile.parent()?.join("Local State")].into_iter().find(|p| p.exists())?;
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(state).ok()?).ok()?;
    use base64::Engine as _;
    let blob = base64::engine::general_purpose::STANDARD.decode(json["os_crypt"]["encrypted_key"].as_str()?).ok()?;
    let blob = blob.strip_prefix(b"DPAPI")?;
    let key = unprotect(blob)?;
    (key.len() == 32).then_some(key)
}

#[cfg(windows)]
fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
    crate::passwords::unprotect(data)
}
#[cfg(not(windows))]
fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
    None
}

/// Ce que donne le déchiffrement d'une valeur.
#[derive(Debug, PartialEq)]
enum Plain {
    Ok(String),
    /// Chiffrement lié à l'application (v20) : volontairement non contourné.
    Protected,
    Bad,
}

/// Déchiffre une valeur Chromium. Depuis la version 24 de la base, la valeur déchiffrée commence
/// par l'empreinte SHA-256 du domaine du cookie : elle est vérifiée (une valeur copiée d'un autre
/// domaine est refusée) puis retirée.
fn chromium_value(enc: &[u8], key: &[u8], host: &str, db_version: i64) -> Plain {
    use aes_gcm::aead::{Aead, KeyInit};
    use sha2::Digest;
    let mut plain = if enc.starts_with(b"v20") {
        return Plain::Protected;
    } else if enc.starts_with(b"v10") || enc.starts_with(b"v11") {
        if enc.len() < 3 + 12 + 16 {
            return Plain::Bad;
        }
        let Ok(cipher) = aes_gcm::Aes256Gcm::new_from_slice(key) else { return Plain::Bad };
        match cipher.decrypt(aes_gcm::Nonce::from_slice(&enc[3..15]), &enc[15..]) {
            Ok(p) => p,
            Err(_) => return Plain::Bad,
        }
    } else {
        // Très anciennes versions : valeur chiffrée directement avec DPAPI.
        match unprotect(enc) {
            Some(p) => p,
            None => return Plain::Bad,
        }
    };
    let res = (|| {
        let body = if db_version >= 24 {
            let hash = sha2::Sha256::digest(host.as_bytes());
            if plain.len() < 32 || plain[..32] != hash[..] {
                return Plain::Bad;
            }
            &plain[32..]
        } else {
            &plain[..]
        };
        match std::str::from_utf8(body) {
            Ok(s) => Plain::Ok(s.to_string()),
            Err(_) => Plain::Bad,
        }
    })();
    plain.fill(0);
    res
}

/// Temps Chromium (microsecondes depuis le 1er janvier 1601) → secondes depuis 1970.
fn chromium_time(t: i64) -> f64 {
    t as f64 / 1_000_000.0 - 11_644_473_600.0
}

fn chromium_cookies(conn: &rusqlite::Connection, key: &[u8]) -> Read {
    let mut out = Read { cookies: Vec::new(), protected: 0, skipped: 0 };
    let version: i64 = conn.query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| r.get::<_, String>(0)).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    // top_frame_site_key : cookies « partitionnés » (rangés par site parent) : pas importés.
    let partition = if conn.prepare("SELECT top_frame_site_key FROM cookies LIMIT 0").is_ok() { "top_frame_site_key = ''" } else { "1" };
    let sql = format!(
        "SELECT host_key, name, value, CAST(encrypted_value AS BLOB), path, expires_utc, is_secure, is_httponly, samesite, has_expires
         FROM cookies WHERE {partition} ORDER BY last_access_utc DESC"
    );
    let Ok(mut st) = conn.prepare(&sql) else { return out };
    let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Vec<u8>>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
            r.get::<_, i64>(8)?,
            r.get::<_, i64>(9)?,
        ))
    }) else {
        return out;
    };
    let now = crate::store::now() as f64;
    for row in rows {
        let Ok((host, name, mut value, mut enc, path, expires, secure, http_only, same_site, has_expires)) = row else {
            out.skipped += 1;
            continue;
        };
        if out.cookies.len() >= MAX_COOKIES {
            break;
        }
        let expires = (has_expires != 0 && expires != 0).then(|| chromium_time(expires));
        if expires.is_some_and(|e| e <= now) {
            out.skipped += 1;
            continue;
        }
        let plain = if enc.is_empty() { Plain::Ok(std::mem::take(&mut value)) } else { chromium_value(&enc, key, &host, version) };
        enc.fill(0);
        wipe_string(&mut value);
        let value = match plain {
            Plain::Ok(v) => v,
            Plain::Protected => {
                out.protected += 1;
                continue;
            }
            Plain::Bad => {
                out.skipped += 1;
                continue;
            }
        };
        // Chromium : -1 non précisé (traité comme Lax), 0 None, 1 Lax, 2 Strict.
        let same_site = match same_site {
            0 => 0,
            2 => 2,
            _ => 1,
        };
        push(&mut out, Cookie { name, value, domain: host, path, expires, secure: secure != 0, http_only: http_only != 0, same_site });
    }
    out
}

// ---------- Firefox (Firefox, Waterfox, LibreWolf, Floorp, Zen) ----------

fn firefox_cookies(conn: &rusqlite::Connection) -> Read {
    let mut out = Read { cookies: Vec::new(), protected: 0, skipped: 0 };
    // originAttributes vide : profil normal (ni conteneur, ni navigation privée, ni cookie partitionné).
    let Ok(mut st) = conn.prepare(
        "SELECT host, name, value, path, expiry, isSecure, isHttpOnly, sameSite FROM moz_cookies
         WHERE originAttributes = '' ORDER BY lastAccessed DESC",
    ) else {
        return out;
    };
    let Ok(rows) = st.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, i64>(4)?,
            r.get::<_, i64>(5)?,
            r.get::<_, i64>(6)?,
            r.get::<_, i64>(7)?,
        ))
    }) else {
        return out;
    };
    let now = crate::store::now() as f64;
    for row in rows {
        let Ok((host, name, value, path, expiry, secure, http_only, same_site)) = row else {
            out.skipped += 1;
            continue;
        };
        if out.cookies.len() >= MAX_COOKIES {
            break;
        }
        // Secondes, ou millisecondes depuis Firefox 142.
        let expires = if expiry > 100_000_000_000 { expiry as f64 / 1000.0 } else { expiry as f64 };
        if expires <= now {
            out.skipped += 1;
            continue;
        }
        // Firefox : 0 None, 1 Lax, 2 Strict (autre valeur : non précisé, traité comme Lax).
        let same_site = match same_site {
            0 => 0,
            2 => 2,
            _ => 1,
        };
        push(&mut out, Cookie { name, value, domain: host, path, expires: Some(expires), secure: secure != 0, http_only: http_only != 0, same_site });
    }
    out
}

// ---------- Vérifications ----------

/// Ajoute le cookie s'il est valide (sinon il est compté comme écarté et sa valeur effacée).
fn push(out: &mut Read, mut c: Cookie) {
    c.domain = c.domain.to_ascii_lowercase();
    // SameSite=None exige Secure : sinon le navigateur le refuserait, on le passe en Lax.
    if c.same_site == 0 && !c.secure {
        c.same_site = 1;
    }
    if valid(&c) {
        out.cookies.push(c);
    } else {
        out.skipped += 1;
    }
}

fn valid(c: &Cookie) -> bool {
    let host = c.domain.strip_prefix('.').unwrap_or(&c.domain);
    let ctl = |s: &str| s.chars().any(|ch| ch.is_control());
    let domain_ok = !host.is_empty()
        && host.len() <= 253
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..")
        && host.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_');
    let name_ok = !c.name.is_empty() && !ctl(&c.name) && !c.name.contains([';', '=', ' ', '\t']);
    let value_ok = !ctl(&c.value) && !c.value.contains(';');
    let path_ok = c.path.starts_with('/') && c.path.len() <= 1024 && !ctl(&c.path) && !c.path.contains(';');
    let size_ok = c.name.len() + c.value.len() <= 4096;
    // Préfixes de sécurité : __Secure- exige Secure ; __Host- exige Secure, le chemin « / » et un
    // cookie d'hôte (pas de domaine).
    let lower = c.name.to_ascii_lowercase();
    let prefix_ok = if lower.starts_with("__host-") {
        c.secure && c.path == "/" && !c.domain.starts_with('.')
    } else if lower.starts_with("__secure-") {
        c.secure
    } else {
        true
    };
    domain_ok && name_ok && value_ok && path_ok && size_ok && prefix_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cookie(name: &str, value: &str, domain: &str) -> Cookie {
        Cookie { name: name.into(), value: value.into(), domain: domain.into(), path: "/".into(), expires: None, secure: true, http_only: true, same_site: 1 }
    }

    #[test]
    fn verifications() {
        assert!(valid(&cookie("SID", "abc", ".google.com")));
        assert!(valid(&cookie("sess", "", "www.exemple.fr")));
        assert!(!valid(&cookie("", "x", "a.fr")));
        assert!(!valid(&cookie("a", "x;y", "a.fr")));
        assert!(!valid(&cookie("a", "x\ny", "a.fr")));
        assert!(!valid(&cookie("a", "x", "localhost")));
        assert!(!valid(&cookie("a", "x", "a..fr")));
        assert!(!valid(&cookie("a", "x", "a.fr/evil")));
        assert!(!valid(&cookie("a", &"x".repeat(5000), "a.fr")));
        assert!(valid(&cookie("__Host-id", "x", "a.fr")));
        assert!(!valid(&cookie("__Host-id", "x", ".a.fr")));
        let mut c = cookie("__Secure-id", "x", "a.fr");
        c.secure = false;
        assert!(!valid(&c));
        assert_eq!(cookie("SID", "", ".accounts.google.com").site(), "google.com");
    }

    #[test]
    fn dechiffrement_chromium() {
        use aes_gcm::aead::{Aead, KeyInit};
        use sha2::Digest;
        let key = [7u8; 32];
        let nonce = [1u8; 12];
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).unwrap();
        let enc = |plain: &[u8]| {
            let mut v = b"v10".to_vec();
            v.extend_from_slice(&nonce);
            v.extend(cipher.encrypt(aes_gcm::Nonce::from_slice(&nonce), plain).unwrap());
            v
        };
        // Base ancienne (version < 24) : la valeur seule.
        assert_eq!(chromium_value(&enc(b"jeton"), &key, ".a.fr", 23), Plain::Ok("jeton".into()));
        // Base récente : empreinte du domaine devant la valeur, vérifiée.
        let mut p = sha2::Sha256::digest(b".a.fr").to_vec();
        p.extend_from_slice(b"jeton");
        assert_eq!(chromium_value(&enc(&p), &key, ".a.fr", 24), Plain::Ok("jeton".into()));
        // Valeur d'un autre domaine recopiée ici : refusée.
        assert_eq!(chromium_value(&enc(&p), &key, ".b.fr", 24), Plain::Bad);
        // Mauvaise clé, valeur abîmée, chiffrement lié à l'application.
        assert_eq!(chromium_value(&enc(b"jeton"), &[8u8; 32], ".a.fr", 23), Plain::Bad);
        assert_eq!(chromium_value(b"v10abc", &key, ".a.fr", 23), Plain::Bad);
        assert_eq!(chromium_value(b"v20xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", &key, ".a.fr", 24), Plain::Protected);
    }

    #[test]
    fn bases() {
        use aes_gcm::aead::{Aead, KeyInit};
        let key = [3u8; 32];
        let cipher = aes_gcm::Aes256Gcm::new_from_slice(&key).unwrap();
        let mut enc = b"v10".to_vec();
        enc.extend_from_slice(&[0u8; 12]);
        enc.extend(cipher.encrypt(aes_gcm::Nonce::from_slice(&[0u8; 12]), b"secret".as_ref()).unwrap());
        let future = (crate::store::now() as i64 + 86_400 + 11_644_473_600) * 1_000_000;
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE meta (key TEXT, value TEXT); INSERT INTO meta VALUES ('version', '23');
             CREATE TABLE cookies (host_key TEXT, name TEXT, value TEXT, encrypted_value BLOB, path TEXT, expires_utc INTEGER,
               is_secure INTEGER, is_httponly INTEGER, samesite INTEGER, has_expires INTEGER, top_frame_site_key TEXT, last_access_utc INTEGER);
             CREATE TABLE moz_cookies (host TEXT, name TEXT, value TEXT, path TEXT, expiry INTEGER, isSecure INTEGER,
               isHttpOnly INTEGER, sameSite INTEGER, originAttributes TEXT, lastAccessed INTEGER);",
        )
        .unwrap();
        let ins = "INSERT INTO cookies VALUES (?1, ?2, '', ?3, '/', ?4, 1, 1, ?5, 1, ?6, 0)";
        conn.execute(ins, rusqlite::params![".exemple.fr", "SID", enc, future, 0, ""]).unwrap();
        conn.execute(ins, rusqlite::params![".exemple.fr", "OLD", enc, 13_000_000_000_000_000i64, 1, ""]).unwrap();
        conn.execute(ins, rusqlite::params![".pub.com", "P", enc, future, 1, "https://site.fr"]).unwrap();
        conn.execute(ins, rusqlite::params![".chrome.com", "V20", b"v20aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_vec(), future, 1, ""]).unwrap();
        let r = chromium_cookies(&conn, &key);
        assert_eq!(r.cookies.len(), 1);
        assert_eq!((r.protected, r.skipped), (1, 1));
        let c = &r.cookies[0];
        assert_eq!((c.name.as_str(), c.value.as_str(), c.same_site, c.secure), ("SID", "secret", 0, true));
        assert!(c.expires.unwrap() > crate::store::now() as f64);

        let ms = (crate::store::now() as i64 + 3600) * 1000;
        conn.execute_batch(&format!(
            "INSERT INTO moz_cookies VALUES ('.ff.org', 'a', 'b', '/', {ms}, 1, 0, 2, '', 1);
             INSERT INTO moz_cookies VALUES ('ff.org', 'c', 'd', '/', 1, 0, 0, 0, '', 1);
             INSERT INTO moz_cookies VALUES ('ff.org', 'e', 'f', '/', {ms}, 0, 0, 0, '^userContextId=1', 1);"
        ))
        .unwrap();
        let r = firefox_cookies(&conn);
        assert_eq!(r.cookies.len(), 1);
        assert_eq!(r.skipped, 1);
        assert_eq!((r.cookies[0].domain.as_str(), r.cookies[0].same_site), (".ff.org", 2));
        assert_eq!(sites(&r), vec![("ff.org".to_string(), 1)]);
    }

    #[test]
    fn copie_effacee() {
        let src = std::env::temp_dir().join(format!("lynxi-test-ck-{}", std::process::id()));
        std::fs::write(&src, b"donnees").unwrap();
        let dir = {
            let copy = TempCopy::new(&src).unwrap();
            assert_eq!(std::fs::read(&copy.db).unwrap(), b"donnees");
            copy.dir.clone()
        };
        assert!(!dir.exists());
        let _ = std::fs::remove_file(src);
    }
}
