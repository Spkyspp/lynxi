//! Mises à jour automatiques depuis les « Releases » GitHub du dépôt officiel.
//!
//! Lynxi regarde une fois par jour s'il existe une version plus récente. Si oui, il le propose ;
//! l'installateur n'est téléchargé et lancé que si tu cliques sur « Mettre à jour ». Son empreinte
//! SHA-256 est comparée à celle publiée avec la version avant de le lancer.

use crate::UserEvent;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

/// Dépôt officiel de Lynxi.
pub const REPO: &str = "Spkyspp/lynxi";
const SETUP: &str = "Lynxi-Setup.exe";

/// Version disponible : numéro, installateur, son empreinte, page des nouveautés.
#[derive(Clone, Debug)]
pub struct Update {
    pub version: String,
    pub setup_url: String,
    pub sha_url: String,
    pub page: String,
}

fn agent(timeout: u64) -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .user_agent(concat!("Lynxi/", env!("CARGO_PKG_VERSION")));
    #[cfg(windows)]
    let cfg = cfg.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    cfg.build().new_agent()
}

/// « v0.10.2 » ou « 0.10.2-beta » → (0, 10, 2).
pub fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let v = v.split(['-', '+', ' ']).next()?;
    let mut it = v.split('.').map(|p| p.parse::<u32>().ok());
    let major = it.next()??;
    let minor = it.next().flatten().unwrap_or(0);
    let patch = it.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

/// La version la plus récente publiée (brouillons exclus), si elle est plus récente que celle-ci.
pub fn newest(releases: &serde_json::Value, current: &str) -> Option<Update> {
    let cur = parse_version(current)?;
    let mut best: Option<((u32, u32, u32), Update)> = None;
    for r in releases.as_array()? {
        if r["draft"].as_bool().unwrap_or(true) {
            continue;
        }
        let Some(v) = r["tag_name"].as_str().and_then(parse_version) else { continue };
        if v <= cur || best.as_ref().map(|(b, _)| v <= *b).unwrap_or(false) {
            continue;
        }
        // Seulement des fichiers publiés sur la page des versions de Lynxi.
        let prefix = format!("https://github.com/{REPO}/releases/download/");
        let asset = |name: &str| {
            r["assets"].as_array()?.iter().find(|a| a["name"].as_str() == Some(name))?["browser_download_url"]
                .as_str()
                .filter(|u| u.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase()))
                .map(str::to_string)
        };
        // Sans installateur ou sans empreinte, cette version n'est pas proposée.
        let (Some(setup_url), Some(sha_url)) = (asset(SETUP), asset(&format!("{SETUP}.sha256"))) else { continue };
        let page = r["html_url"].as_str().unwrap_or("").to_string();
        best = Some((v, Update { version: format!("{}.{}.{}", v.0, v.1, v.2), setup_url, sha_url, page }));
    }
    best.map(|(_, u)| u)
}

/// Cherche une mise à jour (fil séparé). `manual` : demandée depuis les paramètres.
pub fn check(proxy: EventLoopProxy<UserEvent>, manual: bool) {
    std::thread::spawn(move || {
        let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=15");
        let res = agent(20)
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .call()
            .and_then(|mut r| r.body_mut().with_config().limit(5_000_000).read_to_string())
            .map_err(|e| e.to_string())
            .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).map_err(|e| e.to_string()))
            .map(|v| newest(&v, env!("CARGO_PKG_VERSION")));
        let _ = proxy.send_event(UserEvent::Update(res, manual));
    });
}

/// Télécharge l'installateur, vérifie son empreinte et l'enregistre dans le dossier temporaire.
pub fn download(u: Update, proxy: EventLoopProxy<UserEvent>) {
    std::thread::spawn(move || {
        let run = || -> Result<PathBuf, String> {
            let a = agent(600);
            let sha = a
                .get(&u.sha_url)
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(10_000).read_to_string())
                .map_err(|e| e.to_string())?;
            let expected = sha.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            if expected.len() != 64 || !expected.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err("empreinte SHA-256 invalide".into());
            }
            let bytes = a
                .get(&u.setup_url)
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(300 << 20).read_to_vec())
                .map_err(|e| e.to_string())?;
            let got: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            if got != expected {
                return Err("le fichier téléchargé est abîmé (empreinte différente)".into());
            }
            let path = std::env::temp_dir().join(format!("Lynxi-Setup-{}.exe", u.version));
            std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
            Ok(path)
        };
        let _ = proxy.send_event(UserEvent::UpdateReady(run()));
    });
}

/// Lance l'installateur en mode silencieux ; il relance Lynxi une fois installé.
pub fn install(path: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(path).arg("/S").spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v0.10.2"), Some((0, 10, 2)));
        assert_eq!(parse_version("1.2"), Some((1, 2, 0)));
        assert_eq!(parse_version("v1.0.0-beta.1"), Some((1, 0, 0)));
        assert!(parse_version("0.10.0") < parse_version("0.11.0"));
        assert!(parse_version("0.9.9") < parse_version("0.10.0"));
        assert_eq!(parse_version("nightly"), None);
    }

    #[test]
    fn plus_recente() {
        let asset = |n: &str| serde_json::json!({ "name": n, "browser_download_url": format!("https://github.com/{REPO}/releases/download/v1/{n}") });
        let rel = |tag: &str, draft: bool, assets: Vec<serde_json::Value>| {
            serde_json::json!({ "tag_name": tag, "draft": draft, "html_url": format!("https://x/{tag}"), "assets": assets })
        };
        let full = || vec![asset("Lynxi-Setup.exe"), asset("Lynxi-Setup.exe.sha256")];
        let list = serde_json::json!([
            rel("v0.12.0", true, full()),                            // brouillon : ignoré
            rel("v0.11.5", false, vec![asset("Lynxi-Setup.exe")]), // sans empreinte : ignoré
            rel("v0.11.0", false, full()),
            rel("v0.9.0", false, full()),
        ]);
        let u = newest(&list, "0.10.0").unwrap();
        assert_eq!(u.version, "0.11.0");
        assert_eq!(u.setup_url, format!("https://github.com/{REPO}/releases/download/v1/Lynxi-Setup.exe"));
        assert!(newest(&list, "0.11.0").is_none());
    }
}
