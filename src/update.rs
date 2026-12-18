//! Mises à jour automatiques depuis les « Releases » GitHub du dépôt officiel.
//!
//! Lynxi regarde une fois par jour s'il existe une version plus récente. Si oui, il le propose ;
//! l'installateur n'est téléchargé et lancé que si tu cliques sur « Mettre à jour ». Son empreinte
//! SHA-256 est comparée à celle publiée avec la version, et sa signature Ed25519 est vérifiée avec
//! la clé publique ci-dessous avant de le lancer. La clé privée qui signe les versions n'est jamais
//! sur GitHub : même quelqu'un qui prendrait le contrôle du dépôt ne pourrait pas publier une mise à
//! jour acceptée par Lynxi. La signature porte aussi sur le numéro de version, pour qu'on ne puisse
//! pas republier une ancienne version sous un nouveau numéro.

use crate::UserEvent;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

/// Dépôt officiel de Lynxi.
pub const REPO: &str = "Spkyspp/lynxi";
const SETUP: &str = "Lynxi-Setup.exe";

/// Clé publique Ed25519 (hexadécimal) qui signe les mises à jour. Créée avec
/// lynxi-sign.exe (`tools/lynxi-sign`) ; la clé privée correspondante reste sur le PC du mainteneur.
/// Vide : aucune mise à jour n'est acceptée.
const UPDATE_KEY: &str = "5badfd0beecb25798c26a89a900a1e33105033f3e9bd3c90eef8fc53be1300cf";

/// Version disponible : numéro, installateur, son empreinte, page des nouveautés.
#[derive(Clone, Debug)]
pub struct Update {
    pub version: String,
    pub setup_url: String,
    pub sha_url: String,
    pub sig_url: String,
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

/// La version la plus récente publiée (brouillons et préversions exclus), si elle est plus récente que celle-ci.
pub fn newest(releases: &serde_json::Value, current: &str) -> Option<Update> {
    let cur = parse_version(current)?;
    let mut best: Option<((u32, u32, u32), Update)> = None;
    for r in releases.as_array()? {
        // Brouillons et préversions (versions de test) : jamais proposés.
        if r["draft"].as_bool().unwrap_or(true) || r["prerelease"].as_bool().unwrap_or(false) {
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
        // Sans installateur, empreinte ou signature, cette version n'est pas proposée.
        let (Some(setup_url), Some(sha_url), Some(sig_url)) =
            (asset(SETUP), asset(&format!("{SETUP}.sha256")), asset(&format!("{SETUP}.sig")))
        else {
            continue;
        };
        let page = r["html_url"].as_str().unwrap_or("").to_string();
        best = Some((v, Update { version: format!("{}.{}.{}", v.0, v.1, v.2), setup_url, sha_url, sig_url, page }));
    }
    best.map(|(_, u)| u)
}

fn from_hex<const N: usize>(s: &str) -> Option<[u8; N]> {
    let s = s.trim();
    if s.len() != N * 2 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Texte signé pour une version : le numéro de version et l'empreinte SHA-256 de l'installateur.
/// Doit rester identique à celui de `tools/lynxi-sign`.
pub fn signed_message(version: &str, sha256_hex: &str) -> String {
    format!("lynxi-update-v1\nversion={version}\nsha256={}\n", sha256_hex.to_ascii_lowercase())
}

/// La signature `sig_hex` (contenu de `Lynxi-Setup.exe.sig`) est-elle valide pour cette version
/// et cette empreinte, avec la clé publique `key_hex` ?
pub fn signature_ok(key_hex: &str, version: &str, sha256_hex: &str, sig_hex: &str) -> bool {
    use ed25519_dalek::{Signature, VerifyingKey};
    let (Some(key), Some(sig)) = (from_hex::<32>(key_hex), from_hex::<64>(sig_hex)) else { return false };
    let Ok(key) = VerifyingKey::from_bytes(&key) else { return false };
    key.verify_strict(signed_message(version, sha256_hex).as_bytes(), &Signature::from_bytes(&sig)).is_ok()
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
            let sig = a
                .get(&u.sig_url)
                .call()
                .and_then(|mut r| r.body_mut().with_config().limit(10_000).read_to_string())
                .map_err(|e| e.to_string())?;
            if !signature_ok(UPDATE_KEY, &u.version, &got, &sig) {
                return Err("signature de la mise à jour invalide : elle n'a pas été installée".into());
            }
            // Dossier neuf, au nom imprévisible : aucun autre programme ne peut y avoir déposé de DLL
            // que l'installateur chargerait, ni remplacer le fichier à l'avance.
            let dir = std::env::temp_dir().join(format!("lynxi-update-{}", crate::random_token()));
            std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
            let path = dir.join(format!("Lynxi-Setup-{}.exe", u.version));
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
        let full = || vec![asset("Lynxi-Setup.exe"), asset("Lynxi-Setup.exe.sha256"), asset("Lynxi-Setup.exe.sig")];
        let list = serde_json::json!([
            rel("v0.12.0", true, full()),                            // brouillon : ignoré
            rel("v0.11.7", false, vec![asset("Lynxi-Setup.exe"), asset("Lynxi-Setup.exe.sha256")]), // sans signature : ignoré
            rel("v0.11.5", false, vec![asset("Lynxi-Setup.exe")]), // sans empreinte : ignoré
            rel("v0.11.0", false, full()),
            rel("v0.9.0", false, full()),
        ]);
        let mut pre = rel("v0.13.0", false, full());
        pre["prerelease"] = true.into(); // préversion : ignorée
        let list = serde_json::Value::Array([vec![pre], list.as_array().unwrap().clone()].concat());
        let u = newest(&list, "0.10.0").unwrap();
        assert_eq!(u.version, "0.11.0");
        assert_eq!(u.setup_url, format!("https://github.com/{REPO}/releases/download/v1/Lynxi-Setup.exe"));
        assert!(newest(&list, "0.11.0").is_none());
    }

    // Même vecteur que dans tools/lynxi-sign : clé de test (graine = 32 octets 0x07).
    const TEST_KEY: &str = "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c";
    const TEST_SIG: &str = "f37cbdb46048bb603a9bcce1590f5e14cb1de5d5a2aaeb897034660a5e3e3542b429646a3e4f6c15bd1794357f358593c53469d4493ddc8bf39a1c995a011f05";

    #[test]
    fn signature() {
        let sha = "ab".repeat(32);
        assert!(signature_ok(TEST_KEY, "0.15.0", &sha, TEST_SIG));
        assert!(signature_ok(TEST_KEY, "0.15.0", &sha.to_uppercase(), &format!("{TEST_SIG}\r\n")));
        // Autre version (ancienne version republiée sous un nouveau numéro) : refusée.
        assert!(!signature_ok(TEST_KEY, "0.16.0", &sha, TEST_SIG));
        // Autre fichier : refusé.
        assert!(!signature_ok(TEST_KEY, "0.15.0", &"cd".repeat(32), TEST_SIG));
        // Signature abîmée, vide, ou clé absente : refusé.
        assert!(!signature_ok(TEST_KEY, "0.15.0", &sha, &TEST_SIG.replace('f', "e")));
        assert!(!signature_ok(TEST_KEY, "0.15.0", &sha, ""));
        assert!(!signature_ok("", "0.15.0", &sha, TEST_SIG));
    }

    #[test]
    fn cle_officielle() {
        assert!(from_hex::<32>(UPDATE_KEY).is_some());
        assert_ne!(UPDATE_KEY, TEST_KEY);
    }
}
