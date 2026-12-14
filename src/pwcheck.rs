//! Bilan des mots de passe enregistrés : fuites connues, mots de passe réutilisés ou faibles.
//!
//! Les fuites sont vérifiées avec Have I Been Pwned (« Pwned Passwords ») par k-anonymat : seuls
//! les 5 premiers caractères de l'empreinte SHA-1 de chaque mot de passe sont envoyés ; la
//! comparaison avec les centaines de réponses possibles se fait ici, sur l'ordinateur.

use crate::passwords::Vault;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Résultat du dernier bilan (lu par la page Mots de passe).
pub static REPORT: Mutex<Option<Value>> = Mutex::new(None);

fn agent() -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("Lynxi password check");
    #[cfg(windows)]
    let cfg = cfg.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    cfg.build().new_agent()
}

/// Empreinte SHA-1 en hexadécimal majuscule.
pub fn sha1_hex(password: &str) -> String {
    Sha1::digest(password.as_bytes()).iter().map(|b| format!("{b:02X}")).collect()
}

/// Nombre de fuites pour cette empreinte, d'après la réponse de l'API pour son préfixe.
fn count_in(body: &str, suffix: &str) -> u64 {
    body.lines()
        .filter_map(|l| l.trim().split_once(':'))
        .find(|(s, _)| s.eq_ignore_ascii_case(suffix))
        .and_then(|(_, n)| n.trim().parse().ok())
        .unwrap_or(0)
}

/// Mot de passe faible : trop court, ou d'un seul type de caractères et pas très long.
pub fn weak(p: &str) -> bool {
    let n = p.chars().count();
    let kinds = [
        p.chars().any(|c| c.is_lowercase()),
        p.chars().any(|c| c.is_uppercase()),
        p.chars().any(|c| c.is_ascii_digit()),
        p.chars().any(|c| !c.is_alphanumeric()),
    ]
    .iter()
    .filter(|k| **k)
    .count();
    n < 8 || (kinds <= 1 && n < 14) || (kinds == 2 && n < 10)
}

/// Lance le bilan dans un fil d'exécution séparé.
pub fn start(vault: Arc<Mutex<Vault>>) {
    {
        let mut r = REPORT.lock().unwrap();
        if r.as_ref().map(|v| v["status"] == "running").unwrap_or(false) {
            return;
        }
        *r = Some(json!({ "status": "running", "done": 0, "total": 0 }));
    }
    std::thread::spawn(move || {
        let logins: Vec<(u64, String)> = vault.lock().unwrap().logins.iter().map(|l| (l.id, l.password.clone())).collect();
        // Réutilisés et faibles : calculés sur place.
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for (_, p) in &logins {
            *uses.entry(p.as_str()).or_default() += 1;
        }
        let reused: Vec<u64> = logins.iter().filter(|(_, p)| uses[p.as_str()] > 1).map(|(id, _)| *id).collect();
        let weak_ids: Vec<u64> = logins.iter().filter(|(_, p)| weak(p)).map(|(id, _)| *id).collect();
        // Fuites : une requête par préfixe d'empreinte.
        let mut by_prefix: HashMap<String, Vec<(u64, String)>> = HashMap::new();
        for (id, p) in &logins {
            let h = sha1_hex(p);
            by_prefix.entry(h[..5].to_string()).or_default().push((*id, h[5..].to_string()));
        }
        let total = by_prefix.len();
        let agent = agent();
        let mut leaked: HashMap<String, u64> = HashMap::new();
        let mut error = None;
        for (i, (prefix, items)) in by_prefix.iter().enumerate() {
            let resp = agent.get(&format!("https://api.pwnedpasswords.com/range/{prefix}")).header("Add-Padding", "true").call();
            match resp.and_then(|mut r| r.body_mut().with_config().limit(2_000_000).read_to_string()) {
                Ok(body) => {
                    for (id, suffix) in items {
                        let n = count_in(&body, suffix);
                        if n > 0 {
                            leaked.insert(id.to_string(), n);
                        }
                    }
                }
                Err(e) => {
                    error = Some(e.to_string());
                    break;
                }
            }
            *REPORT.lock().unwrap() = Some(json!({ "status": "running", "done": i + 1, "total": total }));
        }
        *REPORT.lock().unwrap() = Some(json!({
            "status": if error.is_some() { "error" } else { "done" },
            "error": error,
            "leaked": leaked,
            "reused": reused,
            "weak": weak_ids,
            "count": logins.len(),
            "time": crate::store::now(),
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreintes() {
        // SHA-1 de « password ».
        assert_eq!(sha1_hex("password"), "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
        let body = "1E4C9B93F3F0682250B6CF8331B7EE68FD8:9659365\r\n0018A45C4D1DEF81644B54AB7F969B88D65:0\r\n";
        assert_eq!(count_in(body, "1E4C9B93F3F0682250B6CF8331B7EE68FD8"), 9659365);
        assert_eq!(count_in(body, "0018A45C4D1DEF81644B54AB7F969B88D65"), 0);
        assert!(weak("azerty"));
        assert!(weak("motdepasse"));
        assert!(!weak("Tr0ub4dor&3xyz"));
        assert!(!weak("correct horse battery staple"));
    }
}
