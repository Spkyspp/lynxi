// Import des favoris et de l'historique depuis les autres navigateurs installés.
// Famille Chromium (Chrome, Edge, Brave, Opera, Opera GX, Vivaldi…) : favoris en JSON, historique en SQLite.
// Famille Firefox (Firefox, Waterfox, LibreWolf, Floorp, Zen) : favoris et historique dans places.sqlite.
// N'importe quel navigateur : fichier de favoris HTML exporté (format « Netscape »).
// Les bases sont d'abord copiées dans un dossier temporaire (le navigateur peut être ouvert).
// Les mots de passe s'importent via un fichier CSV exporté par le navigateur (page Mots de passe).

use crate::cookies::TempCopy;
use crate::store::Store;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Famille de navigateur : où sont ses données et sous quelle forme.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// Dossier « User Data » (dans %LOCALAPPDATA%) avec les profils « Default », « Profile 1 »…
    Chromium,
    /// Dossier du profil Opera (dans %APPDATA%), parfois avec un sous-dossier « Default ».
    Opera,
    /// Dossier « Profiles » de la famille Firefox (dans %APPDATA%).
    Firefox,
}

/// (identifiant, nom affiché, famille, dossier relatif)
const SOURCES: &[(&str, &str, Kind, &str)] = &[
    ("chrome", "Google Chrome", Kind::Chromium, "Google/Chrome/User Data"),
    ("edge", "Microsoft Edge", Kind::Chromium, "Microsoft/Edge/User Data"),
    ("firefox", "Mozilla Firefox", Kind::Firefox, "Mozilla/Firefox/Profiles"),
    ("operagx", "Opera GX", Kind::Opera, "Opera Software/Opera GX Stable"),
    ("opera", "Opera", Kind::Opera, "Opera Software/Opera Stable"),
    ("operaair", "Opera Air", Kind::Opera, "Opera Software/Opera Air Stable"),
    ("brave", "Brave", Kind::Chromium, "BraveSoftware/Brave-Browser/User Data"),
    ("vivaldi", "Vivaldi", Kind::Chromium, "Vivaldi/User Data"),
    ("chromium", "Chromium", Kind::Chromium, "Chromium/User Data"),
    ("yandex", "Yandex Browser", Kind::Chromium, "Yandex/YandexBrowser/User Data"),
    ("thorium", "Thorium", Kind::Chromium, "Thorium/User Data"),
    ("cent", "Cent Browser", Kind::Chromium, "CentBrowser/User Data"),
    ("chromebeta", "Google Chrome Beta", Kind::Chromium, "Google/Chrome Beta/User Data"),
    ("chromecanary", "Google Chrome Canary", Kind::Chromium, "Google/Chrome SxS/User Data"),
    ("edgebeta", "Microsoft Edge Beta", Kind::Chromium, "Microsoft/Edge Beta/User Data"),
    ("edgedev", "Microsoft Edge Dev", Kind::Chromium, "Microsoft/Edge Dev/User Data"),
    ("waterfox", "Waterfox", Kind::Firefox, "Waterfox/Profiles"),
    ("librewolf", "LibreWolf", Kind::Firefox, "librewolf/Profiles"),
    ("floorp", "Floorp", Kind::Firefox, "Floorp/Profiles"),
    ("zen", "Zen Browser", Kind::Firefox, "zen/Profiles"),
];

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

pub(crate) fn source(id: &str) -> Option<&'static (&'static str, &'static str, Kind, &'static str)> {
    SOURCES.iter().find(|s| s.0 == id)
}

/// Dossier du profil du navigateur, s'il est installé.
pub(crate) fn profile_dir(id: &str) -> Option<PathBuf> {
    let (_, _, kind, rel) = source(id)?;
    #[cfg(not(windows))]
    return unix_profile(id, kind, rel);
    #[cfg(windows)]
    match kind {
        Kind::Chromium => chromium_profile(env_dir("LOCALAPPDATA")?.join(rel)),
        // Opera garde ses données à la racine, ou (versions récentes) dans « Default ».
        Kind::Opera => {
            let root = env_dir("APPDATA")?.join(rel);
            [root.clone(), root.join("Default")]
                .into_iter()
                .find(|p| p.join("Bookmarks").exists() || p.join("History").exists())
        }
        Kind::Firefox => firefox_profile(env_dir("APPDATA")?.join(rel)),
    }
}

/// Mac et Linux : les mêmes navigateurs, rangés ailleurs.
#[cfg(not(windows))]
fn unix_profile(id: &str, kind: &Kind, rel: &str) -> Option<PathBuf> {
    let home = env_dir("HOME")?;
    // Le dossier de chaque navigateur sous Linux (dans ~/.config, ou à la racine pour la famille Firefox).
    let linux: &[&str] = match id {
        "chrome" => &[".config/google-chrome", ".var/app/com.google.Chrome/config/google-chrome"],
        "chromebeta" => &[".config/google-chrome-beta"],
        "edge" => &[".config/microsoft-edge", ".var/app/com.microsoft.Edge/config/microsoft-edge"],
        "edgebeta" => &[".config/microsoft-edge-beta"],
        "edgedev" => &[".config/microsoft-edge-dev"],
        "brave" => &[".config/BraveSoftware/Brave-Browser", ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser", "snap/brave/current/.config/BraveSoftware/Brave-Browser"],
        "vivaldi" => &[".config/vivaldi"],
        "chromium" => &[".config/chromium", "snap/chromium/common/chromium", ".var/app/org.chromium.Chromium/config/chromium"],
        "yandex" => &[".config/yandex-browser"],
        "thorium" => &[".config/thorium"],
        "opera" => &[".config/opera", "snap/opera/current/.config/opera"],
        "firefox" => &[".mozilla/firefox", ".config/mozilla/firefox", "snap/firefox/common/.mozilla/firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"],
        "waterfox" => &[".waterfox"],
        "librewolf" => &[".librewolf", ".var/app/io.gitlab.librewolf-community/.librewolf"],
        "floorp" => &[".floorp"],
        "zen" => &[".zen", ".var/app/app.zen_browser.zen/.zen"],
        _ => &[],
    };
    let mac = match id {
        "firefox" => "Firefox/Profiles".to_string(),
        "opera" => "com.operasoftware.Opera".into(),
        "operagx" => "com.operasoftware.OperaGX".into(),
        "operaair" => "com.operasoftware.OperaAir".into(),
        "chromecanary" => "Google/Chrome Canary".into(),
        "edge" => "Microsoft Edge".into(),
        "edgebeta" => "Microsoft Edge Beta".into(),
        "edgedev" => "Microsoft Edge Dev".into(),
        _ => rel.trim_end_matches("/User Data").to_string(),
    };
    let dirs: Vec<PathBuf> =
        if cfg!(target_os = "macos") { vec![home.join("Library/Application Support").join(mac)] } else { linux.iter().map(|d| home.join(d)).collect() };
    dirs.into_iter().find_map(|d| match kind {
        Kind::Firefox => firefox_profile(d),
        Kind::Opera => [d.clone(), d.join("Default")].into_iter().find(|p| p.join("Bookmarks").exists() || p.join("History").exists()),
        Kind::Chromium => chromium_profile(d),
    })
}

pub(crate) fn is_firefox(id: &str) -> bool {
    matches!(source(id), Some((_, _, Kind::Firefox, _)))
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
        .find(|p| {
            p.file_name().map(|n| n.to_string_lossy().starts_with("Profile ")).unwrap_or(false)
                && (p.join("History").exists() || p.join("Bookmarks").exists())
        })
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
    SOURCES.iter().filter(|s| profile_dir(s.0).is_some()).map(|s| (s.0, s.1)).collect()
}

/// Favoris d'un fichier HTML exporté par n'importe quel navigateur (format « Netscape Bookmark File »).
pub fn html_bookmarks(html: &str) -> Vec<(String, String)> {
    fn decode(s: &str) -> String {
        s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&amp;", "&")
    }
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(i) = lower[pos..].find("<a ") {
        let start = pos + i;
        let Some(gt) = lower[start..].find('>') else { break };
        let tag = &html[start..start + gt];
        let tag_l = &lower[start..start + gt];
        let Some(end) = lower[start + gt..].find("</a>") else { break };
        let title = decode(html[start + gt + 1..start + gt + end].trim());
        pos = start + gt + end + 4;
        let Some(h) = tag_l.find("href=") else { continue };
        let rest = &tag[h + 5..];
        let url = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split(|c: char| c.is_whitespace()).next().unwrap_or(""),
        };
        let url = decode(url);
        if url.starts_with("http://") || url.starts_with("https://") {
            out.push((url, title));
        }
    }
    out
}

/// Copie une base SQLite (et son journal -wal) dans un dossier temporaire neuf,
/// effacé quand la copie est libérée (même en cas d'erreur).
fn copy_of(db: &Path) -> Result<TempCopy, String> {
    TempCopy::new(db).map_err(|e| format!("{}: {e}", db.display()))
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
    if is_firefox(id) {
        let copy = copy_of(&dir.join("places.sqlite"))?;
        let conn = copy.open()?;
        if bookmarks {
            bm = firefox_bookmarks(&conn);
        }
        if history {
            hist = firefox_history(&conn);
        }
    } else {
        if bookmarks {
            if let Ok(json) = std::fs::read_to_string(dir.join("Bookmarks")) {
                bm = chromium_bookmarks(&json);
            }
        }
        if history && dir.join("History").exists() {
            let copy = copy_of(&dir.join("History"))?;
            hist = chromium_history(&copy.open()?);
        }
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

    #[test]
    fn fichier_html() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p><DT><H3>Barre</H3><DL><p>
<DT><A HREF="https://www.youtube.com/" ADD_DATE="1">YouTube</A>
<DT><a href='https://a.fr/?x=1&amp;y=2'>A &amp; B</a>
<DT><A HREF="javascript:alert(1)">Pas un site</A>
<DT><A HREF="place:sort=8">Dossier Firefox</A>
</DL></DL>"#;
        let b = html_bookmarks(html);
        assert_eq!(b, vec![
            ("https://www.youtube.com/".to_string(), "YouTube".to_string()),
            ("https://a.fr/?x=1&y=2".to_string(), "A & B".to_string()),
        ]);
    }
}
