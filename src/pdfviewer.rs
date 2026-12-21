// Lecteur PDF de Lynxi : PDF.js (Mozilla, Apache-2.0) intégré à l'exécutable.
// Permet de lire, surligner, écrire, dessiner, ajouter des images et enregistrer le PDF annoté.
//
// Le viewer est servi par les pages internes (/pdfjs/…) et lit le document via /pdf-file,
// que Lynxi télécharge lui-même (les sites ne permettent pas de le lire directement).

use crate::pages::percent_decode;
use std::collections::HashMap;
use std::sync::OnceLock;

static ZIP: &[u8] = include_bytes!("../assets/pdfjs.zip");

/// Entrée de l'archive : (début des données, taille compressée, taille, méthode).
type Entry = (usize, usize, usize, u16);

fn index() -> &'static HashMap<String, Entry> {
    static INDEX: OnceLock<HashMap<String, Entry>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let z = ZIP;
        let u16_at = |i: usize| u16::from_le_bytes([z[i], z[i + 1]]) as usize;
        let u32_at = |i: usize| u32::from_le_bytes([z[i], z[i + 1], z[i + 2], z[i + 3]]) as usize;
        let mut map = HashMap::new();
        let Some(eocd) = (0..z.len().saturating_sub(21)).rev().find(|&i| z[i..].starts_with(b"PK\x05\x06")) else { return map };
        let count = u16_at(eocd + 10);
        let mut p = u32_at(eocd + 16);
        for _ in 0..count {
            if !z[p..].starts_with(b"PK\x01\x02") {
                break;
            }
            let method = u16_at(p + 10) as u16;
            let (csize, size) = (u32_at(p + 20), u32_at(p + 24));
            let (nlen, elen, clen) = (u16_at(p + 28), u16_at(p + 30), u16_at(p + 32));
            let local = u32_at(p + 42);
            let name = String::from_utf8_lossy(&z[p + 46..p + 46 + nlen]).replace('\\', "/");
            let start = local + 30 + u16_at(local + 26) + u16_at(local + 28);
            map.insert(name, (start, csize, size, method));
            p += 46 + nlen + elen + clen;
        }
        map
    })
}

/// Fichier du viewer (chemin relatif à pdfjs/).
pub fn file(path: &str) -> Option<Vec<u8>> {
    let &(start, csize, size, method) = index().get(path)?;
    let raw = ZIP.get(start..start + csize)?;
    match method {
        0 => Some(raw.to_vec()),
        8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, size.max(1)).ok(),
        _ => None,
    }
}

pub fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "mjs" | "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "ftl" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "gif" => "image/gif",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Décodage d'un chemin de fichier (un « + » y est un vrai « + », pas une espace).
fn decode_path(s: &str) -> String {
    percent_decode(&s.replace('+', "%2B"))
}

/// Paramètre d'une adresse (décodé).
fn param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next().unwrap_or("");
    query.split('&').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == name).then(|| percent_decode(v))
    })
}

/// Adresse du lecteur pour un PDF.
pub fn viewer_url(pdf: &str, key: &str) -> String {
    let file = format!("/pdf-file?k={key}&u={}", encode(pdf));
    format!("{}?file={}", crate::pages::internal_url("pdfjs/web/viewer.html"), encode(&file))
}

/// Adresse du PDF affiché par le lecteur.
pub fn original(viewer: &str) -> Option<String> {
    let file = param(viewer, "file")?;
    param(&file, "u")
}

/// Paramètres de /pdf-file : (clé, adresse du PDF).
pub fn request_params(uri: &str) -> (String, String) {
    (param(uri, "k").unwrap_or_default(), param(uri, "u").unwrap_or_default())
}

/// L'adresse se termine par .pdf (avant ? et #). Un PDF d'un partage réseau (file://serveur/…) est laissé à WebView2.
pub fn looks_like_pdf(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    (path.starts_with("http://") || path.starts_with("https://") || path.starts_with("file:///")) && path.ends_with(".pdf")
}

/// Nom du fichier, pour l'enregistrement.
pub fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let name = decode_path(path.rsplit('/').next().unwrap_or(""));
    let name: String = name.chars().filter(|c| !c.is_control() && !"\"\\/:*?<>|".contains(*c)).collect();
    if name.is_empty() { "document.pdf".into() } else { name }
}

/// Télécharge le PDF (ou le lit sur le disque pour file://).
pub fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if let Some(rest) = url.strip_prefix("file://") {
        let mut path = decode_path(rest.split(['?', '#']).next().unwrap_or(""));
        // Seulement des PDF : le lecteur ne doit jamais servir à lire d'autres fichiers du PC.
        if !path.to_ascii_lowercase().ends_with(".pdf") {
            return Err("ce fichier n'est pas un PDF".into());
        }
        if cfg!(windows) {
            path = path.trim_start_matches('/').replace('/', "\\");
            // Un disque du PC (C:\…) : jamais un partage réseau, Windows y enverrait l'empreinte du mot de passe.
            if path.as_bytes().get(1) != Some(&b':') {
                return Err("adresse non prise en charge".into());
            }
        }
        return std::fs::read(&path).map_err(|e| e.to_string());
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("adresse non prise en charge".into());
    }
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .user_agent(crate::user_agent());
    #[cfg(windows)]
    let cfg = cfg.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let mut resp = cfg.build().new_agent().get(url).call().map_err(|e| e.to_string())?;
    resp.body_mut().with_config().limit(500 << 20).read_to_vec().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer() {
        assert!(file("web/viewer.html").is_some());
        assert!(file("build/pdf.mjs").map(|b| b.len() > 100_000).unwrap_or(false));
        assert_eq!(mime("build/pdf.worker.mjs"), "text/javascript; charset=utf-8");
        let pdf = "https://exemple.fr/docs/Mon%20fichier.pdf?x=1&y=2";
        let v = viewer_url(pdf, "abc");
        assert_eq!(original(&v).as_deref(), Some(pdf));
        let file = param(&v, "file").unwrap();
        assert_eq!(request_params(&file), ("abc".to_string(), pdf.to_string()));
        assert!(looks_like_pdf("https://a.fr/b.PDF?x"));
        assert!(!looks_like_pdf("https://a.fr/pdf"));
        assert_eq!(file_name(pdf), "Mon fichier.pdf");
        assert_eq!(file_name("file:///C:/a/b+c%20d.pdf"), "b+c d.pdf");
        assert!(looks_like_pdf("file:///C:/a.pdf"));
        assert!(!looks_like_pdf("file://serveur/partage/a.pdf"));
        assert!(fetch("file://serveur/partage/a.pdf").is_err());
        assert!(fetch("file:///C:/Windows/win.ini").is_err());
    }
}
