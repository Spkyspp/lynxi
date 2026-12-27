//! Une seule copie de Lynxi par profil.
//!
//! La première copie écoute sur l'ordinateur lui-même (127.0.0.1, jamais le réseau) et note le port
//! et un jeton secret dans le dossier du profil. Une deuxième copie (icône recliquée, lien ouvert
//! depuis une autre application) lui transmet ses adresses puis se ferme.

use crate::UserEvent;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

const FILE: &str = "lynxi.port";

/// Ce que demande le lancement : liste de raccourcis de la barre des tâches (clic droit sur
/// l'icône de Lynxi) ou lancement ordinaire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Launch {
    /// Lancement ordinaire : liens dans des onglets, ou nouvelle fenêtre sans lien.
    Default,
    /// « Nouvel onglet » : un onglet dans la dernière fenêtre utilisée.
    Tab,
    /// « Nouvelle fenêtre ».
    Window,
    /// « Nouvelle fenêtre privée ».
    Private,
}

impl Launch {
    /// Argument de ligne de commande correspondant (aussi utilisé entre deux copies de Lynxi).
    pub fn arg(self) -> &'static str {
        match self {
            Launch::Default => "",
            Launch::Tab => "--new-tab",
            Launch::Window => "--new-window",
            Launch::Private => "--new-private-window",
        }
    }

    fn from_arg(a: &str) -> Option<Launch> {
        [Launch::Tab, Launch::Window, Launch::Private].into_iter().find(|l| l.arg() == a)
    }
}

/// Mode demandé en ligne de commande (`--new-tab`, `--new-window`, `--new-private-window`).
pub fn startup_launch() -> Launch {
    std::env::args().skip(1).find_map(|a| Launch::from_arg(&a)).unwrap_or(Launch::Default)
}

/// Adresses passées en ligne de commande : liens (http, https) et fichiers à ouvrir.
pub fn startup_urls() -> Vec<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--url" {
            // Windows passe le lien juste après « --url » (un seul argument, même avec des espaces).
            if let Some(u) = args.get(i + 1) {
                out.extend(to_url(u));
            }
            i += 2;
            continue;
        }
        if !a.starts_with("--") {
            out.extend(to_url(a));
        }
        i += 1;
    }
    out
}

/// Lien web tel quel ; chemin d'un fichier existant : adresse file:///.
fn to_url(arg: &str) -> Option<String> {
    let arg = arg.trim();
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(arg.to_string());
    }
    if lower.starts_with("file:///") {
        return Some(arg.to_string());
    }
    // Tests (LYNXI_DEBUG) : ouvrir directement une page interne, comme « lynxi://localhost/settings ».
    if std::env::var_os("LYNXI_DEBUG").is_some() && lower.starts_with("lynxi://localhost/") {
        return Some(crate::pages::internal_url(&arg["lynxi://localhost/".len()..]));
    }
    let path = Path::new(arg);
    if path.is_file() {
        let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        return Some(file_url(&abs.to_string_lossy()));
    }
    None
}

/// Adresse file:/// d'un chemin (« C:\… », « \\serveur\partage\… », ou sa forme longue « \\?\… » de Windows).
pub fn file_url(path: &str) -> String {
    let s = path.replace('\\', "/");
    // Un partage réseau a un serveur : file://serveur/partage/…
    let (share, s) = if let Some(rest) = s.strip_prefix("//?/UNC/") {
        (true, rest)
    } else if let Some(rest) = s.strip_prefix("//?/") {
        (false, rest)
    } else if let Some(rest) = s.strip_prefix("//") {
        (true, rest)
    } else {
        (false, s.as_str())
    };
    let encoded: String = s
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_string(),
            '#' => "%23".to_string(),
            '?' => "%3F".to_string(),
            '%' => "%25".to_string(),
            c => c.to_string(),
        })
        .collect();
    if share || encoded.starts_with('/') { format!("file://{encoded}") } else { format!("file:///{encoded}") }
}

/// Transmet les adresses à la copie déjà ouverte. Renvoie false si elle ne répond pas.
pub fn send_to_running(dir: &Path, urls: &[String], launch: Launch) -> bool {
    let Ok(info) = std::fs::read_to_string(dir.join(FILE)) else { return false };
    let mut parts = info.split_whitespace();
    let (Some(port), Some(token)) = (parts.next().and_then(|p| p.parse::<u16>().ok()), parts.next()) else { return false };
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    #[cfg(windows)]
    crate::win::allow_foreground();
    let mut msg = format!("{token}\n");
    if launch != Launch::Default {
        msg.push_str(launch.arg());
        msg.push('\n');
    }
    for u in urls {
        msg.push_str(&u.replace(['\r', '\n'], ""));
        msg.push('\n');
    }
    msg.push('\n');
    if s.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let mut ok = String::new();
    let _ = s.read_to_string(&mut ok);
    ok.trim() == "ok"
}

/// Écoute les autres copies de Lynxi (fil d'exécution séparé).
pub fn listen(dir: PathBuf, proxy: EventLoopProxy<UserEvent>) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else { return };
    let Ok(addr) = listener.local_addr() else { return };
    let token = crate::random_token();
    let path = dir.join(FILE);
    let tmp = dir.join(format!("{FILE}.tmp"));
    if std::fs::write(&tmp, format!("{} {token}", addr.port())).is_err() || std::fs::rename(&tmp, &path).is_err() {
        return;
    }
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let mut reader = BufReader::new(stream.take(64 * 1024));
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() || line.trim() != token {
                continue;
            }
            let mut urls = Vec::new();
            let mut launch = Launch::Default;
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.trim().is_empty() => break,
                    Ok(_) => {
                        let u = line.trim();
                        if let Some(l) = Launch::from_arg(u) {
                            launch = l;
                            continue;
                        }
                        let l = u.to_ascii_lowercase();
                        if (l.starts_with("http://") || l.starts_with("https://") || l.starts_with("file://")) && urls.len() < 50 {
                            urls.push(u.to_string());
                        }
                    }
                }
            }
            let _ = reader.into_inner().into_inner().write_all(b"ok");
            let _ = proxy.send_event(UserEvent::Open(urls, launch));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses() {
        assert_eq!(to_url("https://exemple.fr/a b").as_deref(), Some("https://exemple.fr/a b"));
        assert_eq!(to_url("javascript:alert(1)"), None);
        assert_eq!(to_url("--profile=x"), None);
        assert_eq!(file_url(r"\\?\C:\a b\c.pdf"), "file:///C:/a%20b/c.pdf");
        assert_eq!(file_url(r"\\?\UNC\nas\photos\1.jpg"), "file://nas/photos/1.jpg");
        assert_eq!(file_url(r"\\nas\photos\1.jpg"), "file://nas/photos/1.jpg");
        let f = std::env::temp_dir().join("lynxi test #1.html");
        std::fs::write(&f, "x").unwrap();
        let u = to_url(f.to_str().unwrap()).unwrap();
        assert!(u.starts_with("file:///") && u.ends_with("lynxi%20test%20%231.html"), "{u}");
        let _ = std::fs::remove_file(f);
    }

    #[test]
    fn modes_de_lancement() {
        for l in [Launch::Tab, Launch::Window, Launch::Private] {
            assert_eq!(Launch::from_arg(l.arg()), Some(l));
        }
        assert_eq!(Launch::from_arg(""), None);
        assert_eq!(Launch::from_arg("--new-tabs"), None);
        assert_eq!(to_url("--new-private-window"), None);
    }
}
