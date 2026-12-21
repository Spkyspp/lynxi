// Recherche dans le texte des pages visitées (comme la « mémoire » d'historique d'Arc ou de Vivaldi) :
// le texte des pages lues est gardé dans un index SQLite FTS5 local (profil/pages.db), jamais
// pour les onglets privés, Tor ou conteneurs, et seulement si l'option est activée.

use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

/// Nombre maximal de pages gardées (les plus anciennes sont retirées).
const MAX_PAGES: i64 = 5000;
/// Texte gardé par page (en caractères).
const MAX_TEXT: usize = 60_000;

enum Job {
    Add(String, String, String, u64),
    Remove(String),
    Clear,
}

fn path() -> PathBuf {
    crate::data_dir().join("profil").join("pages.db")
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA secure_delete=ON;
         CREATE VIRTUAL TABLE IF NOT EXISTS pages USING fts5(url UNINDEXED, title, body, time UNINDEXED,
             tokenize = 'unicode61 remove_diacritics 2');",
    )?;
    Ok(c)
}

/// Fil d'écriture : l'indexation ne ralentit jamais la fenêtre.
fn writer() -> &'static Mutex<Sender<Job>> {
    static W: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    W.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::spawn(move || {
            let Ok(c) = open(&path()) else { return };
            let mut added = 0u32;
            while let Ok(job) = rx.recv() {
                let _ = match job {
                    Job::Add(url, title, body, time) => {
                        added += 1;
                        let r = c.execute("DELETE FROM pages WHERE url = ?1", params![url]).and_then(|_| {
                            c.execute("INSERT INTO pages (url, title, body, time) VALUES (?1, ?2, ?3, ?4)", params![url, title, body, time as i64])
                        });
                        if added % 50 == 0 {
                            let _ = c.execute(
                                "DELETE FROM pages WHERE rowid IN (SELECT rowid FROM pages ORDER BY CAST(time AS INTEGER) DESC LIMIT -1 OFFSET ?1)",
                                params![MAX_PAGES],
                            );
                        }
                        r
                    }
                    Job::Remove(url) => c.execute("DELETE FROM pages WHERE url = ?1", params![url]),
                    Job::Clear => c.execute("DELETE FROM pages", []).and_then(|n| c.execute_batch("VACUUM").map(|_| n)),
                };
            }
        });
        Mutex::new(tx)
    })
}

fn send(job: Job) {
    if let Ok(w) = writer().lock() {
        let _ = w.send(job);
    }
}

/// Ajoute (ou remplace) le texte d'une page.
pub fn add(url: &str, title: &str, text: &str) {
    let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_TEXT).collect();
    if text.len() < 40 {
        return;
    }
    send(Job::Add(url.to_string(), title.to_string(), text, crate::store::now()));
}

pub fn remove(url: &str) {
    send(Job::Remove(url.to_string()));
}

/// Efface tout l'index (historique effacé, ou option désactivée).
pub fn clear() {
    if path().exists() {
        send(Job::Clear);
    }
}

/// Supprime l'index tout de suite (« Effacer les données à la fermeture »).
pub fn delete_files() {
    let p = path();
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", p.display()));
    }
}

/// Requête FTS5 sûre : chaque mot entre guillemets, le dernier en préfixe (« recherche pendant la frappe »).
fn fts_query(q: &str) -> String {
    let words: Vec<String> = q
        .split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric() || *c == '-' || *c == '\'').collect::<String>())
        .filter(|w| !w.is_empty())
        .take(8)
        .map(|w| format!("\"{}\"", w.replace('"', "")))
        .collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} {last}*", rest.join(" ")),
        Some((last, _)) => format!("{last}*"),
        None => String::new(),
    }
}

/// Pages dont le texte contient les mots cherchés : (adresse, titre, extrait, date).
pub fn search(q: &str, limit: usize) -> Vec<(String, String, String, u64)> {
    let query = fts_query(q);
    if query.is_empty() || !path().exists() {
        return Vec::new();
    }
    let Ok(c) = open(&path()) else { return Vec::new() };
    let Ok(mut stmt) = c.prepare(
        "SELECT url, title, snippet(pages, 2, '[[', ']]', '…', 16), time FROM pages WHERE pages MATCH ?1 ORDER BY rank LIMIT ?2",
    ) else {
        return Vec::new();
    };
    let rows = stmt.query_map(params![query, limit as i64], |r| {
        let time: String = r.get::<_, rusqlite::types::Value>(3).map(|v| match v {
            rusqlite::types::Value::Integer(i) => i.to_string(),
            rusqlite::types::Value::Text(t) => t,
            _ => String::new(),
        })?;
        Ok((r.get(0)?, r.get(1)?, r.get(2)?, time.parse().unwrap_or(0)))
    });
    rows.map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default()
}

/// Script qui renvoie le texte visible de la page (lu après son chargement).
pub const TEXT_JS: &str = "(() => { try { return { t: document.title, b: (document.body && document.body.innerText || '').slice(0, 80000) }; } catch (e) { return null; } })()";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requetes() {
        assert_eq!(fts_query("recette tarte"), "\"recette\" \"tarte\"*");
        assert_eq!(fts_query("  \"x\" OR y"), "\"x\" \"OR\" \"y\"*");
        assert_eq!(fts_query("***"), "");
    }

    #[test]
    fn index() {
        let dir = std::env::temp_dir().join(format!("lynxi-fts-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let c = open(&dir.join("t.db")).unwrap();
        c.execute("INSERT INTO pages (url, title, body, time) VALUES ('https://a.fr', 'Tarte', 'Une recette de tarte aux pommes très facile', 1)", []).unwrap();
        let n: i64 = c.query_row("SELECT count(*) FROM pages WHERE pages MATCH ?1", params![fts_query("pomme")], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        // Sans accents : « tres » trouve « très ».
        let n: i64 = c.query_row("SELECT count(*) FROM pages WHERE pages MATCH ?1", params![fts_query("tres facile")], |r| r.get(0)).unwrap();
        assert_eq!(n, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
