// Import des favoris et de l'historique depuis les autres navigateurs installés.
// Chrome, Edge, Brave et Opera : favoris en JSON, historique en SQLite.
// Firefox : favoris et historique dans places.sqlite.
// Les bases sont d'abord copiées dans un dossier temporaire (le navigateur peut être ouvert).
// Les mots de passe s'importent via un fichier CSV exporté par le navigateur (page Mots de passe).

use crate::store::Store;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// (identifiant, nom affiché)
pub const SOURCES: &[(&str, &str)] = &[
    ("chrome", "Google Chrome"),
    ("edge", "Microsoft Edge"),
    ("firefox", "Mozilla Firefox"),
    ("brave", "Brave"),
    ("opera", "Opera"),
    ("operagx", "Opera GX"),
];

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

/// Dossier du profil du navigateur, s'il est installé.
fn profile_dir(id: &str) -> Option<PathBuf> {
    let local = env_dir("LOCALAPPDATA");
    let roaming = env_dir("APPDATA");
    match id {
        "chrome" => chromium_profile(local?.join("Google/Chrome/User Data")),
        "edge" => chromium_profile(local?.join("Microsoft/Edge/User Data")),
        "brave" => chromium_profile(local?.join("BraveSoftware/Brave-Browser/User Data")),
        "opera" => Some(roaming?.join("Opera Software/Opera Stable")).filter(|p| p.join("History").exists()),
        "operagx" => Some(roaming?.join("Opera Software/Opera GX Stable")).filter(|p| p.join("History").exists()),
        "firefox" => firefox_profile(roaming?.join("Mozilla/Firefox/Profiles")),
        _ => None,
    }
}

/// Profil « Default », sinon le premier « Profile N » utilisé.
fn chromium_profile(user_data: PathBuf) -> Option<PathBuf> {
    let default = user_data.join("Default");
    if default.join("History").exists() || default.join("Bookmarks").exists() {
        return Some(default);
    }
    std::fs::read_dir(&user_data)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.file_name().map(|n| n.to_string_lossy().starts_with("Profile ")).unwrap_or(false) && p.join("History").exists())
}

/// Le profil Firefox le plus utilisé (celui dont places.sqlite est le plus gros).
fn firefox_profile(profiles: PathBuf) -> Option<PathBuf> {
    std::fs::read_dir(profiles)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter_map(|p| std::fs::metadata(p.join("places.sqlite")).ok().map(|m| (m.len(), p)))
        .max_by_key(|(len, _)| *len)
        .map(|(_, p)| p)
}

/// Navigateurs trouvés sur ce PC.
pub fn detect() -> Vec<(&'static str, &'static str)> {
    SOURCES.iter().copied().filter(|(id, _)| profile_dir(id).is_some()).collect()
}

/// Copie une base SQLite (et son journal -wal) dans un dossier temporaire, puis l'ouvre.
fn open_copy(db: &Path) -> Result<(rusqlite::Connection, PathBuf), String> {
    let tmp = std::env::temp_dir().join(format!("lynxeye-import-{}-{}", std::process::id(), crate::store::now()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let name = db.file_name().ok_or("nom de fichier")?;
    let dest = tmp.join(name);
    std::fs::copy(db, &dest).map_err(|e| format!("{}: {e}", db.display()))?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", db.display()));
        if side.exists() {
            let _ = std::fs::copy(&side, PathBuf::from(format!("{}{ext}", dest.display())));
        }
    }
    let conn = rusqlite::Connection::open(&dest).map_err(|e| e.to_string())?;
    Ok((conn, tmp))
}

// ---------- Chromium (Chrome, Edge, Brave, Opera) ----------

pub fn chromium_bookmarks(json: &str) -> Vec<(String, String)> {
    fn walk(node: &Value, out: &mut Vec<(String, String)>) {
        if node["type"] == "url" {
            if let (Some(url), Some(name)) = (node["url"].as_str(), node["name"].as_str()) {
                if url.starts_with("http") {
                    out.push((url.to_string(), name.to_string()));
                }
            }
        }
        if let Some(children) = node["children"].as_array() {
            for c in children {
                walk(c, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<Value>(json) {
        if let Some(roots) = v["roots"].as_object() {
            for r in roots.values() {
                walk(r, &mut out);
            }
        }
    }
    out
}

/// Historique Chromium : temps en microsecondes depuis le 1er janvier 1601.
pub fn chromium_history(conn: &rusqlite::Connection) -> Vec<(String, String, u64)> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT url, title, last_visit_time FROM urls WHERE hidden = 0 AND url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT 3000",
    ) {
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, i64>(2)?)));
        if let Ok(rows) = rows {
            for (url, title, t) in rows.flatten() {
                let unix = (t / 1_000_000 - 11_644_473_600).max(0) as u64;
                out.push((url, title.unwrap_or_default(), unix));
            }
        }
    }
    out
}

// ---------- Firefox ----------

pub fn firefox_bookmarks(conn: &rusqlite::Connection) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT p.url, COALESCE(b.title, p.title, '') FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id
         WHERE b.type = 1 AND p.url LIKE 'http%' ORDER BY b.dateAdded DESC",
    ) {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// Historique Firefox : temps en microsecondes depuis 1970.
pub fn firefox_history(conn: &rusqlite::Connection) -> Vec<(String, String, u64)> {
    let mut out = Vec::new();
    if let Ok(mut st) = conn.prepare(
        "SELECT url, COALESCE(title, ''), last_visit_date FROM moz_places
         WHERE last_visit_date IS NOT NULL AND hidden = 0 AND url LIKE 'http%' ORDER BY last_visit_date DESC LIMIT 3000",
    ) {
        if let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) {
            for (url, title, t) in rows.flatten() {
                out.push((url, title, (t / 1_000_000).max(0) as u64));
            }
        }
    }
    out
}

/// Importe depuis un navigateur. Renvoie (favoris ajoutés, pages d'historique ajoutées).
pub fn import(id: &str, bookmarks: bool, history: bool, store: &mut Store) -> Result<(usize, usize), String> {
    let dir = profile_dir(id).ok_or("navigateur introuvable")?;
    let (mut bm, mut hist) = (Vec::new(), Vec::new());
    let mut cleanup = Vec::new();
    if id == "firefox" {
        let (conn, tmp) = open_copy(&dir.join("places.sqlite"))?;
        if bookmarks {
            bm = firefox_bookmarks(&conn);
        }
        if history {
            hist = firefox_history(&conn);
        }
        cleanup.push(tmp);
    } else {
        if bookmarks {
            if let Ok(json) = std::fs::read_to_string(dir.join("Bookmarks")) {
                bm = chromium_bookmarks(&json);
            }
        }
        if history && dir.join("History").exists() {
            let (conn, tmp) = open_copy(&dir.join("History"))?;
            hist = chromium_history(&conn);
            cleanup.push(tmp);
        }
    }
    for t in cleanup {
        let _ = std::fs::remove_dir_all(t);
    }
    Ok((store.import_bookmarks(bm), store.import_history(hist)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let json = r#"{"roots":{"bookmark_bar":{"children":[{"type":"url","name":"Rust","url":"https://rust-lang.org"},
            {"type":"folder","children":[{"type":"url","name":"Docs","url":"https://docs.rs"}]}]},"other":{"children":[]}}}"#;
        assert_eq!(chromium_bookmarks(json).len(), 2);

        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE urls (url TEXT, title TEXT, last_visit_time INTEGER, hidden INTEGER);
             INSERT INTO urls VALUES ('https://a.fr', 'A', 13350000000000000, 0);
             CREATE TABLE moz_places (id INTEGER, url TEXT, title TEXT, last_visit_date INTEGER, hidden INTEGER);
             INSERT INTO moz_places VALUES (1, 'https://b.fr', 'B', 1700000000000000, 0);
             CREATE TABLE moz_bookmarks (fk INTEGER, type INTEGER, title TEXT, dateAdded INTEGER);
             INSERT INTO moz_bookmarks VALUES (1, 1, 'Bé', 1);",
        )
        .unwrap();
        let h = chromium_history(&conn);
        assert_eq!(h[0].2, 1_705_526_400);
        assert_eq!(firefox_history(&conn)[0].2, 1_700_000_000);
        assert_eq!(firefox_bookmarks(&conn), vec![("https://b.fr".to_string(), "Bé".to_string())]);
    }
}
