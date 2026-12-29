// « Onglet dans un autre pays » : les onglets de ce type passent par le réseau Tor,
// avec une sortie dans le pays choisi. Les sites voient une adresse IP de ce pays.
//
// Tor (programme officiel du Tor Project) est installé avec Lynxi dans le dossier tor\.
// Il n'est lancé que quand on ouvre un onglet de ce type, et arrêté à la fermeture.

use crate::UserEvent;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

/// Pays proposés : (code, nom, fuseau horaire, drapeau). Pays où Tor a beaucoup de sorties.
pub const COUNTRIES: &[(&str, &str, &str, &str)] = &[
    ("us", "États-Unis", "America/New_York", "🇺🇸"),
    ("ca", "Canada", "America/Toronto", "🇨🇦"),
    ("gb", "Royaume-Uni", "Europe/London", "🇬🇧"),
    ("de", "Allemagne", "Europe/Berlin", "🇩🇪"),
    ("nl", "Pays-Bas", "Europe/Amsterdam", "🇳🇱"),
    ("fr", "France", "Europe/Paris", "🇫🇷"),
    ("ch", "Suisse", "Europe/Zurich", "🇨🇭"),
    ("se", "Suède", "Europe/Stockholm", "🇸🇪"),
    ("fi", "Finlande", "Europe/Helsinki", "🇫🇮"),
    ("at", "Autriche", "Europe/Vienna", "🇦🇹"),
    ("pl", "Pologne", "Europe/Warsaw", "🇵🇱"),
    ("ro", "Roumanie", "Europe/Bucharest", "🇷🇴"),
    ("es", "Espagne", "Europe/Madrid", "🇪🇸"),
    ("it", "Italie", "Europe/Rome", "🇮🇹"),
    ("jp", "Japon", "Asia/Tokyo", "🇯🇵"),
    ("sg", "Singapour", "Asia/Singapore", "🇸🇬"),
    ("au", "Australie", "Australia/Sydney", "🇦🇺"),
];

/// Drapeau du pays en image (data: URL) : Windows n'affiche pas les drapeaux en emoji.
/// Dessins : flag-icons (MIT), dans assets/flags.
pub fn flag(code: &str) -> String {
    use base64::Engine;
    let svg = match code {
        "us" => include_str!("../assets/flags/us.svg"),
        "ca" => include_str!("../assets/flags/ca.svg"),
        "gb" => include_str!("../assets/flags/gb.svg"),
        "de" => include_str!("../assets/flags/de.svg"),
        "nl" => include_str!("../assets/flags/nl.svg"),
        "fr" => include_str!("../assets/flags/fr.svg"),
        "ch" => include_str!("../assets/flags/ch.svg"),
        "se" => include_str!("../assets/flags/se.svg"),
        "fi" => include_str!("../assets/flags/fi.svg"),
        "at" => include_str!("../assets/flags/at.svg"),
        "pl" => include_str!("../assets/flags/pl.svg"),
        "ro" => include_str!("../assets/flags/ro.svg"),
        "es" => include_str!("../assets/flags/es.svg"),
        "it" => include_str!("../assets/flags/it.svg"),
        "jp" => include_str!("../assets/flags/jp.svg"),
        "sg" => include_str!("../assets/flags/sg.svg"),
        "au" => include_str!("../assets/flags/au.svg"),
        _ => return String::new(),
    };
    format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
}

pub fn country(code: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    COUNTRIES.iter().find(|c| c.0 == code)
}

pub struct Tor {
    child: Child,
    pub socks_port: u16,
    control_port: u16,
    data_dir: PathBuf,
    pub country: String,
    /// Avancement de la connexion (0 à 100).
    pub progress: u8,
}

/// Programme Tor : dans le dossier de Lynxi sous Windows, celui du système ailleurs.
fn tor_paths() -> Option<(PathBuf, Option<PathBuf>)> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if cfg!(windows) {
        let dir = exe_dir.join("tor");
        let tor = dir.join("tor.exe");
        return tor.exists().then(|| (tor, Some(dir.join("data"))));
    }
    // Mac : dans l'application.
    let app = exe_dir.join("../Resources/tor");
    if cfg!(target_os = "macos") && app.join("tor").exists() {
        return Some((app.join("tor"), Some(app.join("data"))));
    }
    let local = exe_dir.join("tor").join("tor");
    if local.exists() {
        return Some((local, Some(exe_dir.join("tor").join("data"))));
    }
    for p in ["/usr/bin/tor", "/usr/sbin/tor", "/usr/local/bin/tor", "/opt/homebrew/bin/tor"] {
        if std::path::Path::new(p).exists() {
            return Some((p.into(), Some("/usr/share/tor".into())));
        }
    }
    None
}

pub fn available() -> bool {
    tor_paths().is_some()
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(9150)
}

impl Tor {
    /// Lance Tor avec une sortie dans le pays choisi. L'avancement arrive par UserEvent::Tor.
    pub fn start(country: &str, data_dir: PathBuf, proxy: EventLoopProxy<UserEvent>) -> Result<Tor, String> {
        let (tor, geo) = tor_paths().ok_or("Tor n'est pas installé")?;
        let _ = std::fs::create_dir_all(&data_dir);
        let (socks_port, control_port) = (free_port(), free_port());
        let mut cmd = Command::new(&tor);
        cmd.args(["--SocksPort", &format!("127.0.0.1:{socks_port}")])
            .args(["--ControlPort", &format!("127.0.0.1:{control_port}")])
            .args(["--CookieAuthentication", "1"])
            .arg("--DataDirectory")
            .arg(&data_dir)
            .args(["--ExitNodes", &format!("{{{country}}}")])
            .args(["--StrictNodes", "1"])
            .args(["--ClientOnly", "1"])
            // Tor s'arrête tout seul si Lynxi se ferme brutalement.
            .args(["--__OwningControllerProcess", &std::process::id().to_string()])
            .args(["--Log", "notice stdout"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(geo) = geo {
            cmd.arg("--GeoIPFile").arg(geo.join("geoip")).arg("--GeoIPv6File").arg(geo.join("geoip6"));
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // pas de fenêtre de console
        }
        let mut child = cmd.spawn().map_err(|e| format!("Tor ne démarre pas : {e}"))?;
        // Avancement lu dans le journal de Tor : « Bootstrapped 45% (…) ».
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(rest) = line.split("Bootstrapped ").nth(1) {
                        if let Some(n) = rest.split('%').next().and_then(|n| n.trim().parse::<u8>().ok()) {
                            let _ = proxy.send_event(UserEvent::Tor(n, String::new()));
                        }
                    } else if line.contains("[err]") {
                        let _ = proxy.send_event(UserEvent::Tor(0, line));
                    }
                }
                let _ = proxy.send_event(UserEvent::Tor(0, "stopped".into()));
            });
        }
        Ok(Tor { child, socks_port, control_port, data_dir, country: country.to_string(), progress: 0 })
    }

    /// Change le pays de sortie sans relancer Tor (nouveau circuit).
    pub fn set_country(&mut self, country: &str) {
        self.country = country.to_string();
        let (port, cookie) = (self.control_port, self.data_dir.join("control_auth_cookie"));
        let cc = country.to_string();
        std::thread::spawn(move || {
            let _ = control(port, &cookie, &[&format!("SETCONF ExitNodes={{{cc}}} StrictNodes=1"), "SIGNAL NEWNYM"]);
        });
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Tor {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Envoie des commandes au port de contrôle de Tor.
fn control(port: u16, cookie: &std::path::Path, commands: &[&str]) -> Result<(), String> {
    let cookie = std::fs::read(cookie).map_err(|e| e.to_string())?;
    let hex: String = cookie.iter().map(|b| format!("{b:02X}")).collect();
    let mut s = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let reply = |s: &mut TcpStream, cmd: &str| -> Result<(), String> {
        s.write_all(format!("{cmd}\r\n").as_bytes()).map_err(|e| e.to_string())?;
        let mut buf = [0u8; 512];
        let n = s.read(&mut buf).map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&buf[..n]);
        if text.starts_with("250") { Ok(()) } else { Err(text.trim().to_string()) }
    };
    reply(&mut s, &format!("AUTHENTICATE {hex}"))?;
    for c in commands {
        reply(&mut s, c)?;
    }
    let _ = s.write_all(b"QUIT\r\n");
    Ok(())
}

/// Options du moteur pour les onglets « autre pays » : tout passe par Tor, sans fuite DNS ni WebRTC.
pub fn engine_args(base: &str, socks_port: u16) -> String {
    let base = base.replace("--force-webrtc-ip-handling-policy=default_public_interface_only", "");
    format!(
        "{base} --proxy-server=socks5://127.0.0.1:{socks_port} --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1\" \
         --force-webrtc-ip-handling-policy=disable_non_proxied_udp"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pays_et_options() {
        assert_eq!(country("us").map(|c| c.1), Some("États-Unis"));
        assert!(country("xx").is_none());
        let a = engine_args("--no-pings --force-webrtc-ip-handling-policy=default_public_interface_only", 9050);
        assert!(a.contains("--proxy-server=socks5://127.0.0.1:9050"));
        assert!(a.contains("disable_non_proxied_udp"));
        assert!(!a.contains("default_public_interface_only"));
    }
}
