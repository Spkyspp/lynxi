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
        let s = abs.to_string_lossy().replace('\\', "/");
        let s = s.trim_start_matches("//?/");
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
        return Some(if encoded.starts_with('/') { format!("file://{encoded}") } else { format!("file:///{encoded}") });
    }
    None
}

/// Transmet les adresses à la copie déjà ouverte. Renvoie false si elle ne répond pas.
pub fn send_to_running(dir: &Path, urls: &[String]) -> bool {
    let Ok(info) = std::fs::read_to_string(dir.join(FILE)) else { return false };
    let mut parts = info.split_whitespace();
    let (Some(port), Some(token)) = (parts.next().and_then(|p| p.parse::<u16>().ok()), parts.next()) else { return false };
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_secs(2)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    #[cfg(windows)]
    crate::win::allow_foreground();
    let mut msg = format!("{token}\n");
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
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) if line.trim().is_empty() => break,
                    Ok(_) => {
                        let u = line.trim();
                        let l = u.to_ascii_lowercase();
                        if (l.starts_with("http://") || l.starts_with("https://") || l.starts_with("file:///")) && urls.len() < 50 {
                            urls.push(u.to_string());
                        }
                    }
                }
            }
            let _ = reader.into_inner().into_inner().write_all(b"ok");
            // Icône recliquée (sans adresse) : nouvelle fenêtre, comme Chrome.
            let new_window = urls.is_empty();
            let _ = proxy.send_event(UserEvent::Open(urls, new_window));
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
        let f = std::env::temp_dir().join("lynxi test #1.html");
        std::fs::write(&f, "x").unwrap();
        let u = to_url(f.to_str().unwrap()).unwrap();
        assert!(u.starts_with("file:///") && u.ends_with("lynxi%20test%20%231.html"), "{u}");
        let _ = std::fs::remove_file(f);
    }
}
