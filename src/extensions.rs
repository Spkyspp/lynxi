#![cfg_attr(not(windows), allow(dead_code))]
// Extensions Chrome (Manifest V3) : téléchargement depuis le Chrome Web Store, décompression
// dans %LOCALAPPDATA%\Lynxi\extensions\<id>, puis chargement par WebView2.
//
// Le fichier .crx contient un en-tête signé puis une archive zip. On garde la clé publique
// du développeur dans manifest.json ("key") pour que l'extension garde le même identifiant
// que sur le Web Store.

use base64::Engine as _;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Extensions proposées sur la page Extensions.
pub const SUGGESTED: &[(&str, &str, &str)] = &[
    ("ddkjiahejlhfcafbddmgiahcphecmpfh", "uBlock Origin Lite", "Bloqueur de pubs complet, très léger."),
    ("nngceckbapebfimnlniiiahkandclblb", "Bitwarden", "Gestionnaire de mots de passe libre et chiffré."),
    ("eimadpbcbfnmbkopoojfekhnkhdbieeh", "Dark Reader", "Mode sombre réglable pour tous les sites."),
    ("mnjggcdmjocbbbhaepdhchncahnbgone", "SponsorBlock", "Saute les placements de produits sur YouTube."),
    ("pkehgijcmpdhfbdbbnkijodmdjhbjlgp", "Privacy Badger", "Apprend à bloquer les traqueurs invisibles."),
    ("gebbhagfogifgggkldgodflihgfeippi", "Return YouTube Dislike", "Réaffiche les « Je n'aime pas » sur YouTube."),
];

#[derive(Serialize, Clone)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Page de la fenêtre de l'extension (bouton dans la barre d'outils).
    pub popup: Option<String>,
    /// Page des options.
    pub options: Option<String>,
    /// Icône en data: URL.
    pub icon: String,
    /// Peut lire et modifier tous les sites.
    pub everywhere: bool,
}

/// L'extension a-t-elle accès à tous les sites ?
fn everywhere(m: &serde_json::Value) -> bool {
    let scripts = m.get("content_scripts").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|s| s.get("matches"));
    ["host_permissions", "permissions"].iter().filter_map(|k| m.get(*k)).chain(scripts).filter_map(|v| v.as_array()).flatten()
        .filter_map(|v| v.as_str())
        .any(|p| p == "<all_urls>" || p.split_once("://").is_some_and(|(_, r)| r.starts_with("*/")))
}

/// Identifiant d'extension (32 lettres de a à p) trouvé dans un texte ou une adresse du Web Store.
pub fn parse_id(input: &str) -> Option<String> {
    let b = input.as_bytes();
    (0..b.len().saturating_sub(31)).find_map(|i| {
        let w = &b[i..i + 32];
        let ok = w.iter().all(|c| (b'a'..=b'p').contains(c))
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
            && (i + 32 == b.len() || !b[i + 32].is_ascii_alphanumeric());
        ok.then(|| String::from_utf8_lossy(w).into_owned())
    })
}

/// Identifiant Chrome calculé à partir d'une clé publique.
fn id_from_key(key: &[u8]) -> String {
    Sha256::digest(key)[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| (b'a' + n) as char)
        .collect()
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        v |= ((byte & 0x7f) as u64) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Champs « bytes » d'un message protobuf : (numéro, contenu).
fn proto_fields(b: &[u8]) -> Vec<(u64, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let Some(tag) = varint(b, &mut i) else { break };
        match tag & 7 {
            0 => {
                if varint(b, &mut i).is_none() {
                    break;
                }
            }
            2 => {
                let Some(len) = varint(b, &mut i) else { break };
                let Some(end) = usize::try_from(len).ok().and_then(|l| i.checked_add(l)) else { break };
                if end > b.len() {
                    break;
                }
                out.push((tag >> 3, &b[i..end]));
                i = end;
            }
            5 => i += 4,
            1 => i += 8,
            _ => break,
        }
    }
    out
}

/// Sépare un fichier .crx (version 3) : (archive zip, clé publique correspondant à l'identifiant).
/// Un fichier qui n'a pas la clé de l'extension demandée est refusé.
pub fn parse_crx<'a>(data: &'a [u8], id: &str) -> Result<(&'a [u8], Vec<u8>), String> {
    if data.len() < 12 || &data[..4] != b"Cr24" {
        return Err("fichier d'extension invalide".into());
    }
    let version = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let len = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if version != 3 || 12 + len > data.len() {
        return Err("format d'extension non pris en charge".into());
    }
    let header = &data[12..12 + len];
    let key = proto_fields(header)
        .into_iter()
        .filter(|(n, _)| *n == 2 || *n == 3)
        .filter_map(|(_, proof)| proto_fields(proof).into_iter().find(|(n, _)| *n == 1).map(|(_, k)| k.to_vec()))
        .find(|k| id_from_key(k) == id)
        .ok_or("fichier d'extension invalide")?;
    Ok((&data[12 + len..], key))
}

/// Décompresse une archive zip dans `dest` (méthodes « stockée » et « deflate »).
pub fn unzip(zip: &[u8], dest: &Path) -> Result<usize, String> {
    let u16_at = |i: usize| zip.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |i: usize| zip.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    // Fin du répertoire central.
    let eocd = (0..zip.len().saturating_sub(21)).rev().take(70_000).find(|&i| zip[i..].starts_with(b"PK\x05\x06"))
        .ok_or("archive zip invalide")?;
    let count = u16_at(eocd + 10).ok_or("archive zip invalide")?;
    let mut p = u32_at(eocd + 16).ok_or("archive zip invalide")?;
    let mut total = 0usize;
    for _ in 0..count {
        if !zip.get(p..).map(|z| z.starts_with(b"PK\x01\x02")).unwrap_or(false) {
            return Err("archive zip abîmée".into());
        }
        let method = u16_at(p + 10).ok_or("archive zip invalide")?;
        let csize = u32_at(p + 20).ok_or("archive zip invalide")?;
        let usize_ = u32_at(p + 24).ok_or("archive zip invalide")?;
        let (nlen, elen, clen) = (u16_at(p + 28).ok_or("archive zip invalide")?, u16_at(p + 30).ok_or("archive zip invalide")?, u16_at(p + 32).ok_or("archive zip invalide")?);
        let local = u32_at(p + 42).ok_or("archive zip invalide")?;
        let name = String::from_utf8_lossy(zip.get(p + 46..p + 46 + nlen).ok_or("archive zip invalide")?).replace('\\', "/");
        p += 46 + nlen + elen + clen;

        // Pas de chemins qui sortent du dossier de l'extension.
        if name.starts_with('/') || name.split('/').any(|s| s == ".." || s.contains(':')) {
            return Err("archive zip dangereuse".into());
        }
        let out = dest.join(&name);
        if name.ends_with('/') {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        let lnlen = u16_at(local + 26).ok_or("archive zip invalide")?;
        let lelen = u16_at(local + 28).ok_or("archive zip invalide")?;
        let start = local + 30 + lnlen + lelen;
        let raw = zip.get(start..start + csize).ok_or("archive zip tronquée")?;
        let bytes = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 64 << 20).map_err(|_| "décompression impossible")?,
            _ => return Err("méthode de compression non prise en charge".into()),
        };
        if bytes.len() != usize_ {
            return Err("fichier abîmé dans l'archive".into());
        }
        total += bytes.len();
        if total > 200 << 20 {
            return Err("extension trop grosse".into());
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
    }
    Ok(count)
}

/// Télécharge l'extension depuis le Chrome Web Store et la décompresse. Renvoie son dossier.
#[cfg(windows)]
pub fn install(id: &str, root: &Path) -> Result<PathBuf, String> {
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={}.0.0.0&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc",
        crate::chrome_major()
    );
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(90)))
        .user_agent(crate::user_agent())
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .new_agent();
    let mut resp = agent.get(&url).call().map_err(|e| format!("téléchargement impossible : {e}"))?;
    let data = resp
        .body_mut()
        .with_config()
        .limit(150 << 20)
        .read_to_vec()
        .map_err(|e| format!("téléchargement interrompu : {e}"))?;
    unpack(id, &data, root)
}

/// Décompresse un .crx dans root/<id> et ajoute la clé au manifeste.
pub fn unpack(id: &str, data: &[u8], root: &Path) -> Result<PathBuf, String> {
    let (zip, key) = parse_crx(data, id)?;
    let dest = root.join(id);
    let tmp = root.join(format!("{id}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    if let Err(e) = unzip(zip, &tmp) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let mpath = tmp.join("manifest.json");
    let text = std::fs::read_to_string(&mpath).map_err(|_| "manifest.json introuvable".to_string())?;
    let mut manifest: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "manifest.json invalide".to_string())?;
    if let Some(obj) = manifest.as_object_mut() {
        obj.insert("key".into(), base64::engine::general_purpose::STANDARD.encode(key).into());
        shield(obj);
        let _ = std::fs::write(&mpath, serde_json::to_vec_pretty(&manifest).unwrap_or_default());
    }
    // L'ancienne version n'est effacée qu'une fois la nouvelle en place.
    let old = root.join(format!("{id}.old"));
    let _ = std::fs::remove_dir_all(&old);
    let had = dest.exists() && std::fs::rename(&dest, &old).is_ok();
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        if had {
            let _ = std::fs::rename(&old, &dest);
        }
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(dest)
}

/// Pages internes de Lynxi (mots de passe, réglages) : une extension autorisée « sur tous les sites » y injecterait
/// aussi ses scripts. Renvoie true si le manifeste a changé.
fn shield(manifest: &mut serde_json::Map<String, serde_json::Value>) -> bool {
    const OWN: &str = "*://lynxi.localhost/*";
    let mut changed = false;
    for script in manifest.get_mut("content_scripts").and_then(|v| v.as_array_mut()).into_iter().flatten() {
        let Some(script) = script.as_object_mut() else { continue };
        let list = script.entry("exclude_matches").or_insert_with(|| serde_json::json!([]));
        if let Some(list) = list.as_array_mut().filter(|l| !l.iter().any(|m| m == OWN)) {
            list.push(OWN.into());
            changed = true;
        }
    }
    changed
}

/// Au démarrage, avant le moteur : même protection pour les extensions installées par une version plus ancienne.
pub fn shield_installed(root: &Path) {
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let path = e.path().join("manifest.json");
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let Ok(serde_json::Value::Object(mut m)) = serde_json::from_str(text.trim_start_matches('\u{feff}')) else { continue };
        if shield(&mut m) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, serde_json::to_vec_pretty(&m).unwrap_or_default()).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// Texte du manifeste, traduit si c'est un message (__MSG_nom__).
fn localized(dir: &Path, manifest: &serde_json::Value, value: &str, lang: &str) -> String {
    let Some(key) = value.strip_prefix("__MSG_").and_then(|v| v.strip_suffix("__")) else { return value.to_string() };
    let default = manifest.get("default_locale").and_then(|v| v.as_str()).unwrap_or("en");
    for loc in [lang, default, "en"] {
        let path = dir.join("_locales").join(loc).join("messages.json");
        if let Some(msgs) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) {
            if let Some(obj) = msgs.as_object() {
                if let Some(m) = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).and_then(|(_, v)| v.get("message")).and_then(|v| v.as_str()) {
                    return m.to_string();
                }
            }
        }
    }
    key.to_string()
}

/// Extensions installées (dossiers de root).
pub fn installed(root: &Path, lang: &str) -> Vec<Installed> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return out };
    for e in entries.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        if id.len() != 32 || !id.bytes().all(|c| (b'a'..=b'p').contains(&c)) {
            continue;
        }
        let dir = e.path();
        let Some(m) = std::fs::read_to_string(dir.join("manifest.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        else {
            continue;
        };
        let s = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let popup = m.pointer("/action/default_popup").or_else(|| m.pointer("/browser_action/default_popup"))
            .and_then(|v| v.as_str()).map(|p| p.trim_start_matches('/').to_string());
        let options = m.pointer("/options_ui/page").or_else(|| m.get("options_page"))
            .and_then(|v| v.as_str()).map(|p| p.trim_start_matches('/').to_string());
        // La plus grande icône jusqu'à 128 px.
        let icon = m.get("icons").and_then(|v| v.as_object()).and_then(|icons| {
            icons.iter().filter_map(|(k, v)| Some((k.parse::<u32>().ok()?, v.as_str()?))).filter(|(k, _)| *k <= 128).max_by_key(|(k, _)| *k)
                .map(|(_, p)| p.trim_start_matches('/').to_string())
        });
        let icon = icon
            .and_then(|p| std::fs::read(dir.join(p)).ok())
            .filter(|b| b.len() < 200_000)
            .map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
            .unwrap_or_default();
        out.push(Installed {
            name: localized(&dir, &m, &s("name"), lang),
            description: localized(&dir, &m, &s("description"), lang),
            version: s("version"),
            popup,
            options,
            icon,
            everywhere: everywhere(&m),
            id,
        });
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crx_abime_sans_plantage() {
        // Champ de longueur énorme (varint de 2^63) : ne doit pas faire planter.
        let mut b = vec![0x12];
        b.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f]);
        assert!(proto_fields(&b).is_empty());
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse_crx(&crx, "x").is_err());
    }

    #[test]
    fn pages_internes_protegees() {
        let root = std::env::temp_dir().join(format!("lynxi-ext-{}", std::process::id()));
        let dir = root.join("nngceckbapebfimnlniiiahkandclblb");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("manifest.json");
        std::fs::write(&path, r#"{"name":"é","content_scripts":[{"matches":["<all_urls>"]},{"matches":["*://*/*"],"exclude_matches":["*://a.fr/*"]}]}"#).unwrap();
        shield_installed(&root);
        let once = std::fs::read_to_string(&path).unwrap();
        let m: serde_json::Value = serde_json::from_str(&once).unwrap();
        assert_eq!(m["name"], "é");
        assert_eq!(m["content_scripts"][0]["exclude_matches"], serde_json::json!(["*://lynxi.localhost/*"]));
        assert_eq!(m["content_scripts"][1]["exclude_matches"], serde_json::json!(["*://a.fr/*", "*://lynxi.localhost/*"]));
        shield_installed(&root);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), once);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn acces_a_tous_les_sites() {
        let all = |t: &str| everywhere(&serde_json::from_str(t).unwrap());
        assert!(all(r#"{"host_permissions":["https://a.fr/*","<all_urls>"]}"#) && all(r#"{"permissions":["tabs","*://*/*"]}"#));
        assert!(all(r#"{"content_scripts":[{"matches":["https://*/*"]}]}"#));
        assert!(!all(r#"{"permissions":["storage"],"host_permissions":["*://*.youtube.com/*"],"content_scripts":[{"matches":["*://a.fr/*"]}]}"#));
    }

    #[test]
    fn identifiants() {
        assert_eq!(
            parse_id("https://chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh?hl=fr").as_deref(),
            Some("ddkjiahejlhfcafbddmgiahcphecmpfh")
        );
        assert_eq!(parse_id("nngceckbapebfimnlniiiahkandclblb").as_deref(), Some("nngceckbapebfimnlniiiahkandclblb"));
        assert_eq!(parse_id("abc"), None);
        assert_eq!(parse_id("zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"), None);
    }

    #[test]
    fn zip_et_crx() {
        // Archive zip minimale (un fichier stocké) fabriquée à la main.
        let name = b"manifest.json";
        let body = br#"{"name":"Test","version":"1.0","manifest_version":3,"action":{"default_popup":"p.html"}}"#;
        let crc = 0u32; // non vérifié
        let mut z = Vec::new();
        z.extend_from_slice(b"PK\x03\x04\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z.extend_from_slice(name);
        z.extend_from_slice(body);
        let cd = z.len();
        z.extend_from_slice(b"PK\x01\x02\x14\x00\x14\x00\x00\x00\x00\x00\x00\x00\x00\x00");
        z.extend_from_slice(&crc.to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(body.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0u8; 12]);
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(name);
        let cdlen = z.len() - cd;
        z.extend_from_slice(b"PK\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00");
        z.extend_from_slice(&(cdlen as u32).to_le_bytes());
        z.extend_from_slice(&(cd as u32).to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());

        // En-tête CRX3 avec une clé dont l'identifiant est connu.
        let key = b"cle-publique-de-test".to_vec();
        let id = id_from_key(&key);
        let mut proof = vec![0x0a, key.len() as u8];
        proof.extend_from_slice(&key);
        let mut header = vec![0x12, proof.len() as u8];
        header.extend_from_slice(&proof);
        let mut crx = b"Cr24".to_vec();
        crx.extend_from_slice(&3u32.to_le_bytes());
        crx.extend_from_slice(&(header.len() as u32).to_le_bytes());
        crx.extend_from_slice(&header);
        crx.extend_from_slice(&z);

        let root = std::env::temp_dir().join(format!("lynxi-ext-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        // Archive sans clé, ou clé d'une autre extension : refusée.
        assert!(unpack(&id, &z, &root).is_err());
        assert!(unpack("nngceckbapebfimnlniiiahkandclblb", &crx, &root).is_err());
        let dir = unpack(&id, &crx, &root).unwrap();
        let m: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
        assert!(m.get("key").is_some());
        let list = installed(&root, "fr");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "Test");
        assert_eq!(list[0].popup.as_deref(), Some("p.html"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
