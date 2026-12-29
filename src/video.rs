// Téléchargement de vidéos en haute qualité (YouTube et les sites pris en charge par yt-dlp),
// avec choix de la qualité : jusqu'à 8K / HDR, ou le son seul en MP3.
//
// Idée reprise de Prism Download Manager (https://github.com/FortoGraphy/prism-download-manager,
// licence MIT, © 2026 Jan Sechovec et les contributeurs de Prism), réécrite pour Lynxi : comme
// Prism, Lynxi pilote trois programmes libres lancés à part (jamais intégrés à Lynxi) :
// - yt-dlp (Unlicense) trouve les flux vidéo et son de la page et les télécharge ;
// - FFmpeg (build « essentials » de gyan.dev, GPL) assemble l'image et le son en un seul fichier ;
// - Deno (MIT) est le moteur JavaScript isolé dont yt-dlp a besoin pour YouTube.
//
// Sécurité :
// - les programmes ne sont téléchargés qu'à la première utilisation, après accord, depuis les
//   pages GitHub officielles de leurs auteurs, et toujours vérifiés avant d'être lancés :
//   * yt-dlp : la liste des empreintes de la version est signée par la clé OpenPGP des
//     développeurs de yt-dlp (clé RSA inscrite dans Lynxi) ; le programme doit avoir l'empreinte
//     SHA-256 signée. Les nouvelles versions (YouTube change souvent) sont prises une fois par jour
//     au plus, et seulement si leur signature est bonne ;
//   * FFmpeg et Deno : version fixée dans Lynxi avec son empreinte SHA-256 (mise à jour avec Lynxi) ;
//   * à la première utilisation de chaque session, les empreintes des programmes installés sont
//     vérifiées à nouveau : un programme modifié sur le disque n'est jamais lancé ;
// - yt-dlp est lancé sans fichier de configuration, sans extensions (plugins), sans mise à jour
//   automatique, avec seulement le Deno de Lynxi comme moteur JavaScript, et l'adresse de la page
//   est passée après « -- » (elle ne peut pas être lue comme une option) ;
// - aucun cookie ni mot de passe n'est transmis à yt-dlp ;
// - les onglets « autre pays » (Tor) ne peuvent pas l'utiliser : yt-dlp sortirait sans passer par Tor.
#![cfg_attr(not(windows), allow(dead_code))]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::accel::{Notify, Update};

// ---------- Programmes et empreintes ----------

/// Clé publique OpenPGP des développeurs de yt-dlp (« Simon Sawicki (yt-dlp signing key) »),
/// empreinte AC0C BBE6 848D 6A87 3464 AF4E 57CF 6593 3B5A 7581 (fichier public.key du dépôt
/// yt-dlp/yt-dlp) : module RSA 4096 bits, exposant 65537.
const YTDLP_KEY_N: &str = "f4ac5f738c63c0b74b6196de42d5e6f371c0155fb35bd6ff9ea908e4f961197531135428375803399e002b947766fdf66acd480efa9018ac1eb418a7a0edf7d40dff92d1714a11975e44b61e01aaaa2a14a26d56a50e3bce04ecedbb75bad3b1cb113400a80ef04cfb88b765aa9a92fad0d21ccabdbb2f1aa681d37798dbd9da22cef9b3f49ca47f0be3e013d1f8cadcb00dad76cccc7a3e66429d538e3aee97644166754c71750f5f143a9df4b701298d8b0ce712628d6c698d185a26561edcd5a19bb590ece39d2e458eaff204724b2260c7ee93711e6eecfcf9dababa66405b4316bba4b7eda58439e9294986aff23fdc81ea1ff5fef673e84b8ba2a90e47a5b941f012bee167e96a2120ef92e7bee38f7d920f298c976bfd00ed0a2333080eac3f3ca334fe54290a92427e8a35d9ee01cd8e670169474a2bb7c320439823adcbc9ce905a41904e28057df4945d61c308ef5a5cd84fdde8ea15680632d094b2b6e4709916b9663bab9011cbfd391db48cdcae0353d7aab67c66895d5643c9d7b88f49809411be1e4f4e49f2e4bb71ab3726aaf58ef538c705baecd7804f10ef5f717c4a2ff08505bcd70d2bef02002b76aaa53289dc43fca271395f2faab327c10a162a96d7840c4dd027e92bae653a1d5c24e2227c284fb5a38ee14f28a76f7c7d463f86e7a9dcd39f32f10920c812d7f27cfb085fef4623b26493fcd98d";
const YTDLP_KEY_E: u32 = 65537;
const YTDLP_SUMS: &str = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS";
#[cfg(windows)]
const YTDLP_ASSET: &str = "yt-dlp.exe";
#[cfg(target_os = "macos")]
const YTDLP_ASSET: &str = "yt-dlp_macos";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const YTDLP_ASSET: &str = "yt-dlp_linux";
#[cfg(all(target_os = "linux", not(target_arch = "x86_64")))]
const YTDLP_ASSET: &str = "yt-dlp_linux_aarch64";

/// Archive à version fixe : (adresse, empreinte SHA-256 de l'archive, fichiers à extraire :
/// (chemin dans l'archive, nom dans le dossier des outils, empreinte SHA-256 du fichier)).
struct Pinned {
    url: &'static str,
    sha256: &'static str,
    size: u64,
    files: &'static [(&'static str, &'static str, &'static str)],
}

/// FFmpeg 9.1 « essentials » (gyan.dev, publié sur GitHub par son auteur : GyanD/codexffmpeg).
#[cfg(windows)]
const FFMPEG: Pinned = Pinned {
    url: "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip",
    sha256: "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd",
    size: 119_467_219,
    files: &[
        ("ffmpeg-9.1-essentials_build/bin/ffmpeg.exe", "ffmpeg.exe", "ed8f66cb877087a96f5bbb40a2944f0e764f2ad8870d5cb647360d912e62bc07"),
        ("ffmpeg-9.1-essentials_build/bin/ffprobe.exe", "ffprobe.exe", "df0199f606faa88e9ad192732a7c3987acfb647663534c297772e17730611a08"),
    ],
};

/// Deno 2.9.9 (denoland/deno, empreinte identique au fichier .sha256sum officiel).
#[cfg(windows)]
const DENO: Pinned = Pinned {
    url: "https://github.com/denoland/deno/releases/download/v2.9.9/deno-x86_64-pc-windows-msvc.zip",
    sha256: "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade",
    size: 44_360_302,
    files: &[("deno.exe", "deno.exe", "0c4af03c7512cd49fb3133539a75d4df13359ea4dc60fbf0029c8303ec061b88")],
};

/// Taille approximative de ce qui est téléchargé à la première utilisation (pour la demande d'accord).
pub const FIRST_DOWNLOAD_MB: u64 = 185;

/// Une nouvelle version de yt-dlp est cherchée au plus une fois par jour…
const UPDATE_EVERY: u64 = 24 * 3600;
/// … ou au plus une fois par heure si yt-dlp n'a pas réussi à lire une page (souvent : YouTube a changé).
const UPDATE_RETRY: u64 = 3600;

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// Empreintes déjà vérifiées pendant cette session.
static VERIFIED: AtomicBool = AtomicBool::new(false);
/// Une seule installation / mise à jour à la fois.
static INSTALL: Mutex<()> = Mutex::new(());

/// Dossier des outils (commun à tous les profils) : %LOCALAPPDATA%\Lynxi\tools.
pub fn init(dir: PathBuf) {
    let _ = DIR.set(dir);
}

fn dir() -> PathBuf {
    DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("lynxi-tools"))
}

fn exe(name: &str) -> PathBuf {
    let d = dir();
    if cfg!(windows) { d.join(format!("{name}.exe")) } else { d.join(name) }
}

/// État des outils, écrit à côté d'eux.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
struct State {
    /// Empreinte SHA-256 (signée) du yt-dlp installé.
    ytdlp_sha256: String,
    /// Dernière recherche d'une nouvelle version de yt-dlp (secondes depuis 1970).
    checked: u64,
}

fn state_path() -> PathBuf {
    dir().join("tools.json")
}

fn load_state() -> State {
    std::fs::read(state_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_state(s: &State) {
    let _ = std::fs::create_dir_all(dir());
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let tmp = state_path().with_extension("tmp");
        if std::fs::write(&tmp, b).is_ok() {
            let _ = std::fs::rename(tmp, state_path());
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

/// Les programmes nécessaires sont-ils là ? (sans vérifier les empreintes, voir `verify`)
pub fn installed() -> bool {
    if !exe("yt-dlp").is_file() || load_state().ytdlp_sha256.is_empty() {
        return false;
    }
    #[cfg(windows)]
    {
        FFMPEG.files.iter().chain(DENO.files).all(|f| dir().join(f.1).is_file())
    }
    #[cfg(not(windows))]
    {
        which("ffmpeg").is_some()
    }
}

#[cfg(not(windows))]
fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|p| p.is_file()))
}

/// Vérifie (une fois par session) que les programmes installés n'ont pas été modifiés.
/// Un programme abîmé ou modifié est effacé : il sera téléchargé à nouveau.
fn verify() -> Result<(), String> {
    if VERIFIED.load(Ordering::Relaxed) {
        return Ok(());
    }
    let st = load_state();
    let mut bad = Vec::new();
    if sha256_file(&exe("yt-dlp")).as_deref() != Some(st.ytdlp_sha256.as_str()) {
        bad.push(exe("yt-dlp"));
    }
    #[cfg(windows)]
    for (_, name, sha) in FFMPEG.files.iter().chain(DENO.files) {
        let p = dir().join(name);
        if sha256_file(&p).as_deref() != Some(*sha) {
            bad.push(p);
        }
    }
    if !bad.is_empty() {
        for p in &bad {
            let _ = std::fs::remove_file(p);
        }
        return Err("modified".into());
    }
    VERIFIED.store(true, Ordering::Relaxed);
    Ok(())
}

/// Nouvelles envoyées à la fenêtre (onglet d'où vient la demande).
#[derive(Clone)]
pub enum Msg {
    /// Installation des programmes : avancement en %.
    Installing(u8),
    Installed,
    InstallFailed(String),
    /// Qualités proposées pour la vidéo de la page.
    Choices(Info),
    /// La page n'a pas pu être lue (code : "playlist", "drm", "live", "nothing", "tools" ou message de yt-dlp).
    Failed(String),
}

/// Dossier Téléchargements de l'utilisateur.
pub fn downloads_dir() -> PathBuf {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
        if let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Downloads, KNOWN_FOLDER_FLAG(0), None) {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
            if !s.is_empty() {
                return PathBuf::from(s);
            }
        }
    }
    #[cfg(not(windows))]
    return crate::native::user_dir("DOWNLOAD", "Downloads");
    #[cfg(windows)]
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Downloads")
}

/// Nom de fichier provisoire (affiché pendant le téléchargement) d'après le titre de la vidéo.
pub fn file_name(title: &str, audio: bool) -> String {
    let clean: String = title
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        // 150 unités UTF-16 au plus (un emoji en compte deux) : Windows limite un nom à 255.
        .scan(0, |n, c| {
            *n += c.len_utf16();
            (*n <= 150).then_some(c)
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    let clean = if clean.is_empty() { "video" } else { clean };
    // Noms réservés par Windows (« CON », « NUL », « COM1 »…) : impossibles à créer tels quels.
    let base = clean.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.as_bytes()[3].is_ascii_digit());
    let clean = if reserved { format!("_{clean}") } else { clean.to_string() };
    format!("{clean}.{}", if audio { "mp3" } else { "mp4" })
}

// ---------- Téléchargement et vérification des programmes ----------

fn agent(timeout: u64) -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .https_only(true)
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

fn get_small(url: &str) -> Result<Vec<u8>, String> {
    agent(60)
        .get(url)
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(1 << 20).read_to_vec())
        .map_err(|e| e.to_string())
}

/// Télécharge `url` dans `dest` (fichier temporaire) en calculant son empreinte ; `progress(reçus)`.
fn fetch_to(url: &str, dest: &Path, limit: u64, progress: &dyn Fn(u64)) -> Result<String, String> {
    let mut resp = agent(1800).get(url).call().map_err(|e| e.to_string())?;
    let mut body = resp.body_mut().with_config().limit(limit).reader();
    let mut out = File::create(dest).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 << 10];
    let mut got = 0u64;
    loop {
        let n = body.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        got += n as u64;
        progress(got);
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(hex(&h.finalize()))
}

/// Vérifie une signature OpenPGP détachée (version 4, RSA, SHA-256 ou SHA-512, document binaire)
/// faite par la clé de yt-dlp.
pub fn verify_signature(data: &[u8], sig: &[u8]) -> bool {
    verify_signature_with(data, sig, YTDLP_KEY_N, YTDLP_KEY_E)
}

fn verify_signature_with(data: &[u8], sig: &[u8], n_hex: &str, e: u32) -> bool {
    use rsa::{BoxedUint, Pkcs1v15Sign, PublicKey};
    // En-tête du paquet : ancien format (0x88-0x8a) ou nouveau format (0xc2).
    let be = |i: usize, n: usize| -> Option<usize> { Some(sig.get(i..i + n)?.iter().fold(0usize, |a, b| (a << 8) | *b as usize)) };
    let (start, len): (usize, Option<usize>) = match sig.first().copied() {
        Some(0x88) => (2, be(1, 1)),
        Some(0x89) => (3, be(1, 2)),
        Some(0x8a) => (5, be(1, 4)),
        Some(0xc2) => match sig.get(1).copied() {
            Some(l) if l < 192 => (2, Some(l as usize)),
            Some(l) if l < 224 => (3, be(2, 1).map(|l2| ((l as usize - 192) << 8) + l2 + 192)),
            Some(255) => (6, be(2, 4)),
            _ => return false,
        },
        _ => return false,
    };
    let body = len.and_then(|l| sig.get(start..start.checked_add(l)?));
    let Some(b) = body else { return false };
    // version 4, signature d'un document binaire (0x00), RSA (1)
    if b.len() < 6 || b[0] != 4 || b[1] != 0x00 || b[2] != 1 {
        return false;
    }
    let hash_algo = b[3];
    let hashed_len = u16::from_be_bytes([b[4], b[5]]) as usize;
    let hashed_end = 6 + hashed_len;
    let Some(unhashed) = b.get(hashed_end..hashed_end + 2) else { return false };
    let unhashed_len = u16::from_be_bytes([unhashed[0], unhashed[1]]) as usize;
    let mut p = hashed_end + 2 + unhashed_len;
    let Some(left16) = b.get(p..p + 2) else { return false };
    p += 2;
    let Some(bits) = b.get(p..p + 2) else { return false };
    let bits = u16::from_be_bytes([bits[0], bits[1]]) as usize;
    p += 2;
    let Some(mpi) = b.get(p..p + bits.div_ceil(8)) else { return false };
    fn digest<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
        let mut h = D::new();
        for p in parts {
            h.update(p);
        }
        h.finalize().to_vec()
    }
    let len = (hashed_end as u32).to_be_bytes();
    let parts: [&[u8]; 4] = [data, &b[..hashed_end], &[4, 0xff], &len];
    let (digest, scheme) = match hash_algo {
        10 => (digest::<Sha512>(&parts), Pkcs1v15Sign::new::<sha2_011::Sha512>()),
        8 => (digest::<Sha256>(&parts), Pkcs1v15Sign::new::<sha2_011::Sha256>()),
        _ => return false,
    };
    if digest[..2] != left16[..] {
        return false;
    }
    let Some(n) = (0..n_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(n_hex.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()
    else {
        return false;
    };
    let (Ok(n_big), Ok(e_big)) = (BoxedUint::from_be_slice(&n, (n.len() * 8) as u32), BoxedUint::from_be_slice(&e.to_be_bytes(), 32)) else {
        return false;
    };
    let Ok(key) = PublicKey::new(n_big, e_big) else { return false };
    // La signature est complétée par des zéros à gauche jusqu'à la taille de la clé.
    if mpi.len() > n.len() {
        return false;
    }
    let mut s = vec![0u8; n.len() - mpi.len()];
    s.extend_from_slice(mpi);
    rsa::traits::PublicKeyParts::size(&key) == s.len() && key.verify(scheme, &digest, &s).is_ok()
}

/// Empreinte de `name` dans une liste « empreinte  nom » (format de sha256sum).
pub fn sum_for<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        let (h, n) = (it.next()?, it.next()?);
        (n.trim_start_matches('*') == name && h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
    })
}

/// Empreinte signée du yt-dlp de la dernière version.
fn latest_ytdlp_sha() -> Result<String, String> {
    let sums = get_small(YTDLP_SUMS)?;
    let sig = get_small(&format!("{YTDLP_SUMS}.sig"))?;
    if !verify_signature(&sums, &sig) {
        return Err("bad signature".into());
    }
    let sums = String::from_utf8_lossy(&sums);
    sum_for(&sums, YTDLP_ASSET).map(|s| s.to_ascii_lowercase()).ok_or_else(|| "yt-dlp missing from release".into())
}

/// Installe (ou met à jour) yt-dlp si la dernière version signée est différente de celle installée.
fn update_ytdlp(progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    let expected = latest_ytdlp_sha()?;
    let mut st = load_state();
    st.checked = now();
    if st.ytdlp_sha256 == expected && exe("yt-dlp").is_file() {
        save_state(&st);
        return Ok(());
    }
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let url = YTDLP_SUMS.replace("SHA2-256SUMS", YTDLP_ASSET);
    let tmp = dir().join("yt-dlp.download");
    let got = fetch_to(&url, &tmp, 200 << 20, &|n| progress(n, 0));
    match got {
        Ok(h) if h == expected => {}
        Ok(_) => {
            let _ = std::fs::remove_file(&tmp);
            return Err("checksum mismatch (yt-dlp)".into());
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    std::fs::rename(&tmp, exe("yt-dlp")).map_err(|e| e.to_string())?;
    st.ytdlp_sha256 = expected;
    save_state(&st);
    VERIFIED.store(false, Ordering::Relaxed);
    Ok(())
}

/// Installe une archive à version fixe (FFmpeg, Deno) si un de ses fichiers manque.
#[cfg(windows)]
fn install_pinned(p: &Pinned, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    if p.files.iter().all(|f| sha256_file(&dir().join(f.1)).as_deref() == Some(f.2)) {
        return Ok(());
    }
    std::fs::create_dir_all(dir()).map_err(|e| e.to_string())?;
    let tmp = dir().join("archive.download");
    let res = (|| {
        let h = fetch_to(p.url, &tmp, p.size + (1 << 20), &|n| progress(n, p.size))?;
        if h != p.sha256 {
            return Err(format!("checksum mismatch ({})", p.url.rsplit('/').next().unwrap_or("")));
        }
        for (inner, name, sha) in p.files {
            let out = dir().join(format!("{name}.download"));
            let got = unzip_one(&tmp, inner, &out)?;
            if got != *sha {
                let _ = std::fs::remove_file(&out);
                return Err(format!("checksum mismatch ({name})"));
            }
            std::fs::rename(&out, dir().join(name)).map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    res
}

/// Extrait un fichier d'une archive ZIP (méthode « stored » ou « deflate ») ; renvoie son empreinte.
fn unzip_one(zip: &Path, inner: &str, out: &Path) -> Result<String, String> {
    use miniz_oxide::inflate::stream::{inflate, InflateState};
    use miniz_oxide::{DataFormat, MZFlush, MZStatus};
    let bad = || "bad archive".to_string();
    let mut f = File::open(zip).map_err(|e| e.to_string())?;
    let len = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
    // Fin du répertoire central (avec un commentaire de 64 Ko au plus).
    let tail_len = len.min(66_000);
    f.seek(SeekFrom::Start(len - tail_len)).map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len as usize];
    f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    let eocd = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == [0x50, 0x4b, 0x05, 0x06]).ok_or_else(bad)?;
    let le16 = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as u64;
    let le32 = |b: &[u8], i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as u64;
    let cd_size = le32(&tail, eocd + 12);
    let cd_off = le32(&tail, eocd + 16);
    if cd_off + cd_size > len || cd_size > 16 << 20 {
        return Err(bad());
    }
    f.seek(SeekFrom::Start(cd_off)).map_err(|e| e.to_string())?;
    let mut cd = vec![0u8; cd_size as usize];
    f.read_exact(&mut cd).map_err(|e| e.to_string())?;
    let mut i = 0usize;
    let entry = loop {
        if i + 46 > cd.len() || cd[i..i + 4] != [0x50, 0x4b, 0x01, 0x02] {
            return Err(format!("{inner} not found in archive"));
        }
        let method = le16(&cd, i + 10);
        let csize = le32(&cd, i + 20);
        let usize_ = le32(&cd, i + 24);
        let nlen = le16(&cd, i + 28) as usize;
        let xlen = le16(&cd, i + 30) as usize;
        let clen = le16(&cd, i + 32) as usize;
        let off = le32(&cd, i + 42);
        let name = cd.get(i + 46..i + 46 + nlen).ok_or_else(bad)?;
        if name == inner.as_bytes() {
            break (method, csize, usize_, off);
        }
        i += 46 + nlen + xlen + clen;
    };
    let (method, csize, usize_, off) = entry;
    // En-tête local : sa longueur de nom et de champ « extra » peut différer du répertoire central.
    f.seek(SeekFrom::Start(off)).map_err(|e| e.to_string())?;
    let mut lh = [0u8; 30];
    f.read_exact(&mut lh).map_err(|e| e.to_string())?;
    if lh[..4] != [0x50, 0x4b, 0x03, 0x04] {
        return Err(bad());
    }
    let data = off + 30 + le16(&lh, 26) + le16(&lh, 28);
    if data + csize > len {
        return Err(bad());
    }
    f.seek(SeekFrom::Start(data)).map_err(|e| e.to_string())?;
    let mut src = f.take(csize);
    let mut w = File::create(out).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut written = 0u64;
    let mut inbuf = vec![0u8; 256 << 10];
    match method {
        0 => loop {
            let n = src.read(&mut inbuf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            h.update(&inbuf[..n]);
            w.write_all(&inbuf[..n]).map_err(|e| e.to_string())?;
            written += n as u64;
        },
        8 => {
            let mut st = InflateState::new_boxed(DataFormat::Raw);
            let mut outbuf = vec![0u8; 1 << 20];
            let (mut start, mut end) = (0usize, 0usize);
            let mut eof = false;
            loop {
                if start == end && !eof {
                    end = src.read(&mut inbuf).map_err(|e| e.to_string())?;
                    start = 0;
                    eof = end == 0;
                }
                let flush = if eof { MZFlush::Finish } else { MZFlush::None };
                let r = inflate(&mut st, &inbuf[start..end], &mut outbuf, flush);
                start += r.bytes_consumed;
                if r.bytes_written > 0 {
                    h.update(&outbuf[..r.bytes_written]);
                    w.write_all(&outbuf[..r.bytes_written]).map_err(|e| e.to_string())?;
                    written += r.bytes_written as u64;
                }
                match r.status {
                    Ok(MZStatus::StreamEnd) => break,
                    Ok(_) => {
                        if eof && r.bytes_written == 0 && r.bytes_consumed == 0 {
                            return Err(bad());
                        }
                    }
                    Err(miniz_oxide::MZError::Buf) if !eof || r.bytes_written > 0 => {}
                    Err(_) => return Err(bad()),
                }
            }
        }
        _ => return Err(bad()),
    }
    w.flush().map_err(|e| e.to_string())?;
    if written != usize_ {
        return Err(bad());
    }
    Ok(hex(&h.finalize()))
}

/// Installe tout ce qui manque. `progress(étape 1..=3, reçus, total)`.
pub fn install(progress: &dyn Fn(u8, u64, u64)) -> Result<(), String> {
    let _g = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    if !(exe("yt-dlp").is_file() && sha256_file(&exe("yt-dlp")).as_deref() == Some(load_state().ytdlp_sha256.as_str())) {
        update_ytdlp(&|n, t| progress(1, n, t))?;
    }
    #[cfg(windows)]
    {
        install_pinned(&FFMPEG, &|n, t| progress(2, n, t))?;
        install_pinned(&DENO, &|n, t| progress(3, n, t))?;
    }
    VERIFIED.store(false, Ordering::Relaxed);
    verify()
}

/// Avant de s'en servir : vérifie les programmes et prend une nouvelle version de yt-dlp si la
/// dernière recherche date de plus de `every` secondes. Sans Internet ou si GitHub ne répond pas,
/// on continue avec la version installée.
fn ready(every: u64) -> Result<(), String> {
    let _g = INSTALL.lock().unwrap_or_else(|e| e.into_inner());
    if verify().is_err() {
        return Err("tools".into());
    }
    if now().saturating_sub(load_state().checked) >= every {
        let _ = update_ytdlp(&|_, _| {});
        let _ = verify();
    }
    Ok(())
}

// ---------- Lancement de yt-dlp ----------

/// Options communes : aucune configuration, extension ou mise à jour venant d'ailleurs.
fn base_command() -> Command {
    let mut c = Command::new(exe("yt-dlp"));
    c.args(["--ignore-config", "--no-plugin-dirs", "--no-update", "--no-colors", "--no-playlist", "--no-cookies-from-browser"]);
    c.arg("--cache-dir").arg(dir().join("cache"));
    c.arg("--no-js-runtimes");
    #[cfg(windows)]
    {
        c.arg("--js-runtimes").arg(format!("deno:{}", dir().join("deno.exe").display()));
        c.arg("--ffmpeg-location").arg(dir());
    }
    #[cfg(not(windows))]
    if let Some(d) = which("deno") {
        c.arg("--js-runtimes").arg(format!("deno:{}", d.display()));
    }
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Les programmes ne voient pas la configuration de l'utilisateur (yt-dlp, Deno).
    // Sorties en UTF-8 (sinon Windows les écrit dans l'encodage local : « Î » devient illisible).
    c.args(["--encoding", "utf-8"]);
    c.env("PYTHONUTF8", "1").env("PYTHONIOENCODING", "utf-8");
    c.env("DENO_NO_UPDATE_CHECK", "1").env("PYTHONNOUSERSITE", "1").env_remove("PYTHONPATH");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Seules les pages web (http/https) sont passées à yt-dlp.
pub fn allowed_url(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://"))
        && !url.chars().any(|c| c.is_control() || c == ' ')
        && url.len() < 4096
}

/// Adresse d'une vidéo YouTube réduite à la vidéo elle-même : sans la liste de lecture (« &list= »),
/// la position ni les paramètres de suivi. Les autres adresses ne changent pas.
pub fn clean_url(url: &str) -> String {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return url.to_string() };
    let (host, path_query) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = host.to_ascii_lowercase();
    let (path, query) = path_query.split_once('?').unwrap_or((path_query, ""));
    let query = query.split('#').next().unwrap_or("");
    let yt = matches!(host.as_str(), "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com");
    let ok_id = |id: &str| !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if yt && path.trim_end_matches('/') == "/watch" {
        if let Some(id) = query.split('&').find_map(|kv| kv.strip_prefix("v=")).filter(|id| ok_id(id)) {
            return format!("https://www.youtube.com/watch?v={id}");
        }
    }
    if host == "youtu.be" {
        let id = path.trim_start_matches('/').trim_end_matches('/');
        if ok_id(id) {
            return format!("https://www.youtube.com/watch?v={id}");
        }
    }
    url.to_string()
}

/// Processus lancé avec tous ses descendants (yt-dlp.exe lance une copie de lui-même, puis FFmpeg
/// et Deno) : sous Windows, ils sont dans un « job » qui les arrête tous ensemble, y compris
/// quand Lynxi se ferme.
struct Proc {
    child: std::process::Child,
    #[cfg(windows)]
    job: isize,
}

impl Proc {
    fn spawn(mut c: Command) -> Result<Proc, String> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows::Win32::Foundation::HANDLE;
            use windows::Win32::System::JobObjects::*;
            let job = unsafe {
                // Sans groupe de processus, le programme lancé ne serait jamais arrêté : on l'arrête tout de suite.
                let job = match CreateJobObjectW(None, windows::core::PCWSTR::null()) {
                    Ok(j) => j,
                    Err(e) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(e.to_string());
                    }
                };
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
                job.0 as isize
            };
            Ok(Proc { child, job })
        }
        #[cfg(not(windows))]
        Ok(Proc { child })
    }

    fn killer(&self) -> Killer {
        #[cfg(windows)]
        return Killer { job: self.job };
        #[cfg(not(windows))]
        Killer { pid: self.child.id() }
    }
}

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.child.kill();
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Foundation::{CloseHandle, HANDLE};
            let _ = CloseHandle(HANDLE(self.job as *mut core::ffi::c_void));
        }
    }
}

/// Arrête un processus (et ses descendants) depuis un autre fil.
#[derive(Clone, Copy)]
struct Killer {
    #[cfg(windows)]
    job: isize,
    #[cfg(not(windows))]
    pid: u32,
}

impl Killer {
    fn kill(&self) {
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Foundation::HANDLE;
            let _ = windows::Win32::System::JobObjects::TerminateJobObject(HANDLE(self.job as *mut core::ffi::c_void), 1);
        }
        #[cfg(not(windows))]
        {
            let _ = Command::new("kill").arg(self.pid.to_string()).status();
        }
    }
}

/// Lignes d'une sortie de programme, même si elle n'est pas en UTF-8 valide (un caractère illisible
/// ne doit pas arrêter la lecture).
fn lossy_lines<R: Read>(r: R) -> impl Iterator<Item = String> {
    let mut r = BufReader::new(r);
    std::iter::from_fn(move || {
        let mut buf = Vec::new();
        match r.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        }
    })
}

/// Fichier terminé dont le nom contient « [identifiant] » (le plus récent), dans `dir`.
fn find_by_id(dir: &Path, id: &str, audio: bool) -> Option<String> {
    if !safe_id(id) {
        return None;
    }
    let tag = format!("[{id}].");
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.contains(&tag) && !n.ends_with(".part") && !n.ends_with(".ytdl") && (!audio || n.ends_with(".mp3"))
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(_, p)| p.is_file())
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p.display().to_string())
}

/// Dernière ligne « ERROR: … » de yt-dlp, raccourcie.
fn error_line(stderr: &str) -> String {
    let line = stderr
        .lines()
        .rev()
        .find(|l| l.starts_with("ERROR:"))
        .or_else(|| stderr.lines().rev().find(|l| !l.trim().is_empty() && !l.starts_with("[lynxi")))
        .unwrap_or("")
        .trim_start_matches("ERROR:")
        .trim();
    let line = line.split(';').next().unwrap_or(line).trim();
    line.chars().take(220).collect()
}

// ---------- Lecture de la page : qualités proposées ----------

/// Une qualité proposée.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Choice {
    /// « 2160p60 HDR », « 1080p », « Son seul (MP3) »…
    pub label: String,
    /// Hauteur de l'image (0 pour le son seul).
    pub height: u32,
    pub fps: u32,
    pub hdr: bool,
    /// Codec vidéo lisible (« AV1 », « VP9 », « H.264 »).
    pub codec: String,
    /// Taille estimée en octets (0 si inconnue).
    pub size: u64,
    /// Sélecteur de formats passé à yt-dlp (-f).
    pub format: String,
    /// Son seul, converti en MP3.
    pub audio: bool,
    /// Flux à télécharger par Lynxi lui-même, en plusieurs connexions (image, puis son) ; vide si
    /// ces formats ne s'y prêtent pas (yt-dlp s'en charge alors).
    #[serde(default)]
    pub streams: Vec<Stream>,
    /// Conteneur du fichier final quand Lynxi assemble les flux (« mp4 » ou « mkv »).
    #[serde(default)]
    pub ext: String,
    /// Numéro de la vidéo dans une page qui en contient plusieurs (0 : la page n'en a qu'une).
    #[serde(default)]
    pub item: u32,
}

/// Un flux (image ou son) téléchargeable directement : adresse https, taille exacte connue.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Stream {
    pub url: String,
    pub size: u64,
    pub ext: String,
    pub user_agent: String,
}

fn stream_of(f: &Value) -> Option<Stream> {
    let url = s(f, "url");
    let size = num(f, "filesize") as u64;
    let ext = s(f, "ext");
    if s(f, "protocol") != "https" || !url.starts_with("https://") || size == 0 || !media_ext(ext) || url.len() > 8192 {
        return None;
    }
    let ua = f.get("http_headers").and_then(|h| h.get("User-Agent")).and_then(|v| v.as_str()).unwrap_or("Mozilla/5.0");
    Some(Stream { url: url.to_string(), size, ext: ext.to_string(), user_agent: ua.replace(['\r', '\n'], "") })
}

/// Conteneur de l'image et du son assemblés : MP4 si les deux s'y prêtent, sinon MKV.
fn merged_ext(vcodec: &str, acodec: &str) -> &'static str {
    let v = vcodec.to_ascii_lowercase();
    let mp4_video = ["avc", "av01", "hev", "hvc", "h264", "h265"].iter().any(|p| v.starts_with(p));
    if mp4_video && acodec.to_ascii_lowercase().starts_with("mp4a") {
        "mp4"
    } else {
        "mkv"
    }
}

#[derive(Clone, Debug)]
pub struct Info {
    pub title: String,
    /// Identifiant de la vidéo sur le site (pour le nom du fichier).
    pub id: String,
    pub url: String,
    /// Page qui a demandé ce flux (vide : `url` est la page elle-même).
    pub referer: String,
    /// Plusieurs vidéos dans la page : une ligne pour chacune (`Choice::item`).
    pub several: bool,
    pub choices: Vec<Choice>,
}

fn s<'a>(f: &'a Value, k: &str) -> &'a str {
    f.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn num(f: &Value, k: &str) -> f64 {
    f.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn has(codec: &str) -> bool {
    !codec.is_empty() && codec != "none"
}

fn codec_name(vcodec: &str) -> &'static str {
    let c = vcodec.to_ascii_lowercase();
    if c.starts_with("av01") || c.starts_with("av1") {
        "AV1"
    } else if c.starts_with("vp09") || c.starts_with("vp9") {
        "VP9"
    } else if c.starts_with("avc") || c.starts_with("h264") {
        "H.264"
    } else if c.starts_with("hev") || c.starts_with("hvc") || c.starts_with("h265") {
        "H.265"
    } else if c.starts_with("vp8") {
        "VP8"
    } else {
        ""
    }
}

/// Taille d'un format : exacte, approchée, ou estimée d'après son débit et la durée.
fn fmt_size(f: &Value, duration: f64) -> u64 {
    let s = num(f, "filesize").max(num(f, "filesize_approx"));
    if s > 0.0 {
        s as u64
    } else {
        (num(f, "tbr") * duration * 125.0) as u64
    }
}

/// Extension d'un fichier vidéo ou audio. Elle vient de la description envoyée par le site : sans
/// cette liste, un site pourrait faire enregistrer « video.exe » ou « video.hta » dans Téléchargements.
fn media_ext(ext: &str) -> bool {
    const OK: &[&str] = &["mp4", "m4v", "webm", "mkv", "mov", "flv", "3gp", "ts", "m4a", "mp3", "ogg", "oga", "opus", "aac", "flac", "wav"];
    OK.contains(&ext.to_ascii_lowercase().as_str())
}

/// Caractères permis dans un sélecteur de formats (les identifiants de yt-dlp).
fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// Qualités proposées d'après la description JSON de la vidéo (`yt-dlp -J`) : la meilleure image
/// pour chaque hauteur (et sa version HDR à part), du meilleur au moins bon, puis le son seul.
pub fn choices(info: &Value) -> Vec<Choice> {
    let duration = num(info, "duration");
    let formats: Vec<&Value> = info
        .get("formats")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().collect())
        .unwrap_or_default();
    let formats: Vec<&Value> = formats
        .into_iter()
        .filter(|f| {
            !f.get("has_drm").and_then(|v| v.as_bool()).unwrap_or(false)
                && s(f, "protocol") != "mhtml"
        })
        .collect();
    // Les formats sont classés du moins bon au meilleur par yt-dlp.
    let audio: Vec<&Value> = formats.iter().copied().filter(|f| !has(s(f, "vcodec")) && has(s(f, "acodec"))).collect();
    // Pour la vidéo : son AAC (m4a) de préférence, lu partout avec un MP4.
    let best_audio = audio.iter().rev().find(|f| s(f, "ext") == "m4a").or(audio.last()).copied();
    let mut out: Vec<Choice> = Vec::new();
    let mut seen: Vec<(u32, bool, bool)> = Vec::new();
    for f in formats.iter().rev() {
        let (vc, ac) = (s(f, "vcodec"), s(f, "acodec"));
        let height = num(f, "height") as u32;
        if !has(vc) && !(vc.is_empty() && height > 0) {
            continue;
        }
        if height == 0 {
            continue;
        }
        let fps = num(f, "fps").round() as u32;
        let hdr = !matches!(s(f, "dynamic_range"), "" | "SDR");
        let high_fps = fps > 30;
        if seen.contains(&(height, high_fps, hdr)) {
            continue;
        }
        // Identifiant avec des caractères spéciaux (« video=4000000 ») : le format est désigné par sa hauteur.
        let id = Some(s(f, "format_id")).filter(|i| safe_id(i)).map(String::from);
        let muxed = has(ac);
        let (format, size, streams, ext) = match (muxed, best_audio) {
            (false, Some(a)) => (
                format!(
                    "{}+{}/bv*[height<={height}]+ba/b[height<={height}]/b",
                    id.unwrap_or_else(|| format!("bv*[height={height}]")),
                    Some(s(a, "format_id")).filter(|i| safe_id(i)).unwrap_or("ba")
                ),
                fmt_size(f, duration) + fmt_size(a, duration),
                stream_of(f).zip(stream_of(a)).map(|(v, a)| vec![v, a]).unwrap_or_default(),
                merged_ext(vc, s(a, "acodec")).to_string(),
            ),
            _ => (
                format!("{}/b[height<={height}]/b", id.unwrap_or_else(|| format!("b[height={height}]"))),
                fmt_size(f, duration),
                stream_of(f).filter(|_| muxed).map(|v| vec![v]).unwrap_or_default(),
                s(f, "ext").to_string(),
            ),
        };
        seen.push((height, high_fps, hdr));
        let mut label = format!("{height}p");
        if high_fps {
            label.push_str(&fps.to_string());
        }
        if hdr {
            label.push_str(" HDR");
        }
        out.push(Choice { label, height, fps, hdr, codec: codec_name(vc).into(), size, format, audio: false, streams, ext, item: 0 });
    }
    // Du meilleur au moins bon : hauteur, puis images par seconde ; à qualité égale, SDR d'abord
    // (lisible partout), la version HDR juste après.
    out.sort_by(|a, b| b.height.cmp(&a.height).then(b.fps.cmp(&a.fps)).then(a.hdr.cmp(&b.hdr)));
    // Pas plus de 8 lignes : on garde les hauteurs courantes.
    if out.len() > 8 {
        let common = [4320, 2160, 1440, 1080, 720, 480, 360, 240];
        out.retain(|c| common.contains(&c.height));
        out.truncate(8);
    }
    // Site qui ne décrit pas ses formats : on laisse yt-dlp prendre le meilleur.
    if out.is_empty() && formats.iter().any(|f| s(f, "vcodec") != "none") {
        out.push(Choice { label: String::new(), height: 0, fps: 0, hdr: false, codec: String::new(), size: 0, format: "bv*+ba/b".into(), audio: false, streams: vec![], ext: String::new(), item: 0 });
    }
    if let Some(a) = audio.last() {
        out.push(Choice {
            label: String::new(),
            height: 0,
            fps: 0,
            hdr: false,
            codec: String::new(),
            size: fmt_size(a, duration),
            format: "ba/b".into(),
            audio: true,
            streams: vec![],
            ext: String::new(),
            item: 0,
        });
    } else if !out.is_empty() {
        out.push(Choice { label: String::new(), height: 0, fps: 0, hdr: false, codec: String::new(), size: 0, format: "ba/b".into(), audio: true, streams: vec![], ext: String::new(), item: 0 });
    }
    out
}

// ---------- Flux vus passer dans l'onglet ----------

/// Flux vidéo (HLS ou DASH) demandé par une page ou un de ses cadres, et la page qui l'a demandé.
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub url: String,
    pub referer: String,
}

/// Flux récents de chaque onglet (en mémoire seulement) : ils servent quand yt-dlp ne connaît pas la page.
static MEDIA: Mutex<Option<HashMap<u32, Vec<Media>>>> = Mutex::new(None);

fn is_manifest(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    allowed_url(url) && (path.ends_with(".m3u8") || path.ends_with(".mpd"))
}

/// Une requête de l'onglet : retenue si c'est la description d'un flux vidéo.
pub fn saw_request(tab: u32, url: &str, referer: &str) {
    if !is_manifest(url) || !allowed_url(referer) {
        return;
    }
    let mut m = MEDIA.lock().unwrap_or_else(|e| e.into_inner());
    let list = m.get_or_insert_with(HashMap::new).entry(tab).or_default();
    if list.iter().any(|x| x.url == url) {
        return;
    }
    list.push(Media { url: url.into(), referer: referer.into() });
    if list.len() > 60 {
        list.remove(0);
    }
}

/// Nouvelle page dans l'onglet (ou onglet fermé) : ses flux sont oubliés.
pub fn forget_media(tab: u32) {
    if let Some(m) = MEDIA.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        m.remove(&tab);
    }
}

/// Flux à essayer pour la vidéo voulue. `poster` : son image d'attente, qui porte souvent le même
/// numéro que le flux. `feed` : la vidéo est dans un fil où d'autres sont chargées aussi ; sans numéro
/// commun, on ne devine pas (ce serait peut-être une autre vidéo).
pub fn media_for(tab: u32, poster: &str, feed: bool) -> Vec<Media> {
    let m = MEDIA.lock().unwrap_or_else(|e| e.into_inner());
    let list = m.as_ref().and_then(|m| m.get(&tab)).cloned().unwrap_or_default();
    pick_media(&list, poster, feed)
}

/// Flux essayés au plus, dans l'ordre où la page les a demandés (la liste des qualités vient en premier).
const MAX_MEDIA: usize = 4;

fn pick_media(list: &[Media], poster: &str, feed: bool) -> Vec<Media> {
    let ids: Vec<&str> = poster
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| t.len() >= 8 && t.chars().filter(|c| c.is_ascii_digit()).count() >= 4)
        .collect();
    let same: Vec<Media> = list.iter().filter(|m| ids.iter().any(|id| m.url.contains(id))).take(MAX_MEDIA).cloned().collect();
    if !same.is_empty() || feed {
        return same;
    }
    list[list.len().saturating_sub(MAX_MEDIA)..].to_vec()
}

/// Lit la page avec yt-dlp et renvoie les qualités proposées. Si yt-dlp ne sait pas lire la page,
/// les flux qu'elle a demandés (`media`) sont essayés ; la vidéo prend alors le titre de l'onglet.
pub fn probe(url: &str, media: &[Media], title: &str) -> Result<Info, String> {
    let err = match probe_page(url) {
        Err(e) if !matches!(e.as_str(), "drm" | "live" | "tools") => e,
        r => return r,
    };
    let mut best: Option<Info> = None;
    for m in media {
        let info = match probe_once(&m.url, &m.referer) {
            Ok(i) => i,
            Err(e) if e == "drm" || e == "live" => return Err(e),
            Err(_) => continue,
        };
        let qualities = |i: &Info| i.choices.iter().filter(|c| !c.audio && c.height > 0).count();
        if best.as_ref().is_none_or(|b| qualities(&info) > qualities(b)) {
            best = Some(info);
        }
        if best.as_ref().is_some_and(|b| qualities(b) > 1) {
            break;
        }
    }
    let Some(mut info) = best else { return Err(err) };
    let title: String = title.chars().filter(|c| !c.is_control()).take(200).collect();
    if !title.trim().is_empty() {
        info.title = title;
    }
    info.id = String::new();
    Ok(info)
}

fn probe_page(url: &str) -> Result<Info, String> {
    if !allowed_url(url) {
        return Err("unsupported".into());
    }
    ready(UPDATE_EVERY)?;
    match probe_once(url, "") {
        Ok(i) => Ok(i),
        Err(e) if e != "playlist" && e != "drm" && e != "nothing" => {
            // YouTube change souvent : on essaie avec une version plus récente de yt-dlp.
            if now().saturating_sub(load_state().checked) >= UPDATE_RETRY {
                let before = load_state().ytdlp_sha256;
                ready(0)?;
                if load_state().ytdlp_sha256 != before {
                    return probe_once(url, "");
                }
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}

/// En-têtes attendus par les sites qui ne donnent leurs flux qu'à leur propre page.
fn referer_args(c: &mut Command, referer: &str) {
    if allowed_url(referer) {
        c.arg("--add-headers").arg(format!("Referer:{referer}"));
        let origin: String = referer.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
        c.arg("--add-headers").arg(format!("Origin:{origin}"));
    }
}

/// Vidéos proposées au plus quand une page (ou un message) en contient plusieurs ; au-delà, c'est une
/// liste de lecture.
const MAX_ITEMS: usize = 8;

fn probe_once(url: &str, referer: &str) -> Result<Info, String> {
    let mut c = base_command();
    referer_args(&mut c, referer);
    c.arg("--playlist-items").arg(format!("1:{}", MAX_ITEMS + 1));
    c.args(["-J", "--no-warnings", "--"]).arg(url);
    let mut p = Proc::spawn(c)?;
    let killer = p.killer();
    // Une page qui ne répond pas ne bloque pas indéfiniment.
    let done = Arc::new(AtomicBool::new(false));
    let d2 = done.clone();
    std::thread::spawn(move || {
        for _ in 0..120 {
            std::thread::sleep(Duration::from_secs(1));
            if d2.load(Ordering::Relaxed) {
                return;
            }
        }
        killer.kill();
    });
    let mut err = String::new();
    let stderr = p.child.stderr.take();
    let errt = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(mut e) = stderr {
            let _ = e.by_ref().take(1 << 20).read_to_string(&mut s);
        }
        s
    });
    let mut out = Vec::new();
    if let Some(mut o) = p.child.stdout.take() {
        let _ = o.by_ref().take(64 << 20).read_to_end(&mut out);
    }
    let _ = p.child.wait();
    done.store(true, Ordering::Relaxed);
    err.push_str(&errt.join().unwrap_or_default());
    // En cas d'erreur, yt-dlp écrit « null » (ou rien).
    let v: Value = match serde_json::from_slice(&out) {
        Ok(v @ Value::Object(_)) => v,
        _ => return Err(if err.contains("Unsupported URL") || err.contains("No video could be found") { "nothing".into() } else { error_line(&err) }),
    };
    read_info(&v, url, referer)
}

/// Qualités proposées d'après la réponse de yt-dlp : une vidéo, ou une page qui en contient quelques-unes.
fn read_info(v: &Value, url: &str, referer: &str) -> Result<Info, String> {
    if s(v, "_type") != "playlist" {
        return read_video(v, url, referer);
    }
    let entries: Vec<(u32, &Value)> = v
        .get("entries")
        .and_then(|e| e.as_array())
        .map(|a| a.iter().enumerate().filter(|(_, e)| e.is_object()).map(|(i, e)| (i as u32 + 1, e)).collect())
        .unwrap_or_default();
    if entries.len() > MAX_ITEMS || s(v, "extractor_key").starts_with("Youtube") {
        return Err("playlist".into());
    }
    let mut videos = Vec::new();
    let mut err = "nothing".to_string();
    for (n, e) in entries {
        match read_video(e, url, referer) {
            Ok(mut i) => {
                i.choices.iter_mut().for_each(|c| c.item = n);
                videos.push(i);
            }
            Err(e) => err = e,
        }
    }
    if videos.len() < 2 {
        return videos.pop().ok_or(err);
    }
    // Plusieurs vidéos : la meilleure qualité de chacune.
    let title = Some(s(v, "title")).filter(|t| !t.is_empty()).map(String::from).unwrap_or_else(|| videos[0].title.clone());
    let choices = videos.into_iter().filter_map(|i| i.choices.into_iter().next()).collect();
    Ok(Info { title: title.chars().filter(|c| !c.is_control()).take(200).collect(), id: String::new(), url: url.into(), referer: referer.into(), several: true, choices })
}

fn read_video(v: &Value, url: &str, referer: &str) -> Result<Info, String> {
    if v.get("is_live").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("live".into());
    }
    let list = choices(v);
    if list.is_empty() {
        let drm = v.get("formats").and_then(|f| f.as_array()).map(|a| a.iter().any(|f| f.get("has_drm").and_then(|d| d.as_bool()).unwrap_or(false))).unwrap_or(false);
        return Err(if drm { "drm" } else { "nothing" }.into());
    }
    let title = s(v, "title").chars().filter(|c| !c.is_control()).take(200).collect();
    let id = s(v, "id").to_string();
    Ok(Info { title, id: if safe_id(&id) { id } else { String::new() }, url: url.into(), referer: referer.into(), several: false, choices: list })
}

// ---------- Téléchargement ----------

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

struct Job {
    ctl: Arc<AtomicU8>,
    killer: Arc<Mutex<Option<Killer>>>,
    /// Commande du téléchargement multi-connexion en cours (flux d'une vidéo).
    inner: Arc<Mutex<Option<Arc<AtomicU8>>>>,
}

static JOBS: Mutex<Option<HashMap<u32, Job>>> = Mutex::new(None);

/// Ce qu'il faut pour lancer (ou relancer) un téléchargement de vidéo.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: u32,
    pub url: String,
    /// Page qui a demandé ce flux, et nom du fichier final ; vides quand `url` est la page de la vidéo.
    pub referer: String,
    pub name: String,
    /// Numéro de la vidéo dans la page (voir Choice::item).
    pub item: u32,
    /// Dossier où ranger le fichier final.
    pub dir: PathBuf,
    /// Sélecteur de formats (Choice::format).
    pub format: String,
    pub audio: bool,
    /// Taille estimée (pour la barre de progression).
    pub size: u64,
    /// Limite de vitesse en octets par seconde (0 = sans limite).
    pub limit: u64,
    /// Connexions par flux quand Lynxi télécharge lui-même (0 ou 1 : yt-dlp s'en charge).
    pub connections: usize,
    /// Choix fait dans la liste (flux, conteneur, titre) ; absent après un redémarrage : la page
    /// est alors relue pour retrouver les mêmes formats.
    pub choice: Option<(Choice, String, String)>,
}

/// Dossier des morceaux en cours, gardé pour reprendre après une pause (même après avoir fermé Lynxi).
pub fn temp_dir(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!(".lynxi-video-{id}"))
}

pub fn is_running(id: u32) -> bool {
    JOBS.lock().unwrap().as_ref().map(|j| j.contains_key(&id)).unwrap_or(false)
}

fn signal(id: u32, v: u8) -> bool {
    let jobs = JOBS.lock().unwrap();
    let Some(j) = jobs.as_ref().and_then(|j| j.get(&id)) else { return false };
    j.ctl.store(v, Ordering::Relaxed);
    if let Some(c) = &*j.inner.lock().unwrap() {
        c.store(v, Ordering::Relaxed);
    }
    if let Some(k) = *j.killer.lock().unwrap() {
        k.kill();
    }
    true
}

pub fn pause(id: u32) -> bool {
    signal(id, PAUSE)
}

pub fn cancel(id: u32) -> bool {
    signal(id, CANCEL)
}

/// Efface les morceaux d'un téléchargement abandonné.
pub fn discard(dir: &Path, id: u32) {
    let t = temp_dir(dir, id);
    if t.file_name().map(|n| n.to_string_lossy().starts_with(".lynxi-video-")).unwrap_or(false) {
        let _ = std::fs::remove_dir_all(t);
    }
}

/// Met en pause tous les téléchargements (fermeture de Lynxi) : ils reprendront au prochain lancement.
pub fn pause_all() {
    let ids: Vec<u32> = JOBS.lock().unwrap().as_ref().map(|j| j.keys().copied().collect()).unwrap_or_default();
    for id in ids {
        pause(id);
    }
}

/// Lit une ligne de progression « [lynxi] reçus total estimation vitesse » (« NA » si inconnu).
fn parse_progress(line: &str) -> Option<(u64, u64, u64)> {
    let rest = line.strip_prefix("[lynxi] ")?;
    let v: Vec<u64> = rest.split_whitespace().map(|x| x.parse::<f64>().map(|f| f as u64).unwrap_or(0)).collect();
    if v.len() < 4 {
        return None;
    }
    Some((v[0], v[1].max(v[2]), v[3]))
}

/// Lance (ou reprend) un téléchargement dans un fil à part.
pub fn start(req: Request, notify: Notify) {
    let id = req.id;
    let ctl = Arc::new(AtomicU8::new(RUN));
    let killer = Arc::new(Mutex::new(None));
    let inner = Arc::new(Mutex::new(None));
    {
        let mut jobs = JOBS.lock().unwrap();
        let jobs = jobs.get_or_insert_with(HashMap::new);
        if jobs.contains_key(&id) {
            return;
        }
        jobs.insert(id, Job { ctl: ctl.clone(), killer: killer.clone(), inner: inner.clone() });
    }
    std::thread::spawn(move || {
        let res = run(&req, &ctl, &killer, &inner, &notify);
        JOBS.lock().unwrap().as_mut().map(|j| j.remove(&id));
        let state = ctl.load(Ordering::Relaxed);
        let upd = match (state, res) {
            (CANCEL, _) => {
                discard(&req.dir, id);
                Update::Canceled
            }
            // Pause demandée à l'instant où il se termine : il est bien terminé.
            (_, Ok(path)) => {
                discard(&req.dir, id);
                Update::Done(path)
            }
            (PAUSE, _) => Update::Paused,
            (_, Err(e)) => Update::Failed(e),
        };
        notify(id, upd);
    });
}

fn run(req: &Request, ctl: &AtomicU8, killer: &Mutex<Option<Killer>>, inner: &Mutex<Option<Arc<AtomicU8>>>, notify: &Notify) -> Result<String, String> {
    notify(req.id, Update::Progress { received: 0, total: req.size, speed: 0, connections: 0, parts: vec![] });
    if !allowed_url(&req.url) || !req.format.chars().all(|c| c.is_ascii_alphanumeric() || "+/[]<=*-_.".contains(c)) {
        return Err("invalid request".into());
    }
    ready(UPDATE_EVERY).map_err(|_| "tools".to_string())?;
    if ctl.load(Ordering::Relaxed) != RUN {
        return Err(String::new());
    }
    std::fs::create_dir_all(&req.dir).map_err(|e| e.to_string())?;
    let tmp = temp_dir(&req.dir, req.id);
    let _ = std::fs::create_dir_all(&tmp);
    hide(&tmp);
    // Image et son téléchargés par Lynxi en plusieurs connexions, puis assemblés par FFmpeg.
    // Si le site refuse (adresse expirée, 403…), yt-dlp prend le relais.
    if !req.audio && req.connections > 1 {
        match run_accelerated(req, &tmp, ctl, killer, inner, notify) {
            Ok(Some(file)) => return Ok(file),
            Ok(None) => {}
            Err(e) => return Err(e),
        }
        if ctl.load(Ordering::Relaxed) != RUN {
            return Err(String::new());
        }
        clear_streams(&tmp);
    }
    let mut c = base_command();
    c.args(["--newline", "--progress", "--no-simulate", "--no-mtime", "--windows-filenames", "--continue"]);
    c.args(["--progress-template", "download:[lynxi] %(progress.downloaded_bytes)s %(progress.total_bytes)s %(progress.total_bytes_estimate)s %(progress.speed)s"]);
    c.args(["--progress-template", "postprocess:[lynxi-pp] %(progress.postprocessor)s"]);
    c.args(["--print", "after_move:[lynxi-file] %(id)s|%(filepath)s"]);
    c.arg("-P").arg(&req.dir).arg("-P").arg(format!("temp:{}", tmp.display()));
    referer_args(&mut c, &req.referer);
    if req.item > 0 {
        c.arg("--playlist-items").arg(req.item.to_string());
    }
    if req.name.is_empty() {
        c.args(["-o", "%(title).150B [%(id)s].%(ext)s"]);
    } else {
        // Un flux n'a pas de vrai titre (« master ») : le fichier prend celui de l'onglet.
        let clean = file_name(&req.name, false);
        let stem = clean.strip_suffix(".mp4").unwrap_or(&clean);
        let taken = |s: &str| ["mp4", "mkv", "webm", "mp3"].iter().any(|e| req.dir.join(format!("{s}.{e}")).exists());
        let stem = std::iter::once(stem.to_string()).chain((1..1000).map(|n| format!("{stem} ({n})"))).find(|s| !taken(s)).unwrap_or_default();
        c.arg("-o").arg(format!("{}.%(ext)s", stem.replace('%', "%%")));
    }
    c.args(["-N", "4"]);
    if req.limit > 0 {
        c.arg("--limit-rate").arg(req.limit.to_string());
    }
    c.arg("-f").arg(&req.format);
    if req.audio {
        c.args(["-x", "--audio-format", "mp3", "--audio-quality", "0"]);
    } else {
        // MP4 quand l'image et le son s'y prêtent (H.264, AV1 avec AAC), sinon MKV.
        c.args(["--merge-output-format", "mp4/mkv"]);
    }
    c.arg("--").arg(&req.url);
    let mut p = Proc::spawn(c)?;
    *killer.lock().unwrap() = Some(p.killer());
    if ctl.load(Ordering::Relaxed) != RUN {
        p.killer().kill();
    }
    let stderr = p.child.stderr.take();
    let errt = std::thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr {
            for l in lossy_lines(e) {
                if s.len() < 64 << 10 {
                    s.push_str(&l);
                    s.push('\n');
                }
            }
        }
        s
    });
    // Plusieurs flux (image puis son) : le compteur repart de zéro pour chacun.
    let (mut base, mut last, mut last_total) = (0u64, 0u64, 0u64);
    let mut file = String::new();
    let mut video_id = String::new();
    if let Some(o) = p.child.stdout.take() {
        for line in lossy_lines(o) {
            if let Some((got, total, speed)) = parse_progress(&line) {
                if got + (1 << 20) < last {
                    base += last_total.max(last);
                }
                last = got;
                last_total = total;
                let received = base + got;
                let total = req.size.max(base + total).max(received);
                notify(req.id, Update::Progress { received, total, speed, connections: 0, parts: vec![] });
            } else if line.starts_with("[lynxi-pp] ") {
                let total = req.size.max(base + last_total);
                notify(req.id, Update::Progress { received: total, total, speed: 0, connections: 0, parts: vec![] });
            } else if let Some(f) = line.strip_prefix("[lynxi-file] ") {
                // « identifiant|chemin » : l'identifiant permet de retrouver le fichier si le chemin
                // a été mal transmis (encodage des caractères).
                let (id, path) = f.trim().split_once('|').unwrap_or(("", f.trim()));
                video_id = id.to_string();
                file = path.to_string();
            }
        }
    }
    let status = p.child.wait().map_err(|e| e.to_string())?;
    *killer.lock().unwrap() = None;
    drop(p);
    let err = errt.join().unwrap_or_default();
    if ctl.load(Ordering::Relaxed) != RUN {
        return Err(String::new());
    }
    if status.success() && !Path::new(&file).is_file() {
        if let Some(f) = find_by_id(&req.dir, &video_id, req.audio) {
            file = f;
        }
    }
    if !status.success() || file.is_empty() || !Path::new(&file).is_file() {
        let e = error_line(&err);
        return Err(if e.is_empty() { "yt-dlp".into() } else { e });
    }
    crate::threats::check_file(&file, &req.url, "")?;
    Ok(file)
}

/// Efface les flux téléchargés par Lynxi (avant de laisser yt-dlp recommencer).
fn clear_streams(tmp: &Path) {
    if let Ok(rd) = std::fs::read_dir(tmp) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("stream") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Taille maximale d'une requête vers YouTube (au-delà, le site ralentit la connexion).
const CHUNK: u64 = 10 << 20;

/// Téléchargement multi-connexion des flux, puis assemblage. `Ok(None)` : pas possible ici,
/// yt-dlp prend le relais ; `Err("")` : mis en pause ou annulé.
fn run_accelerated(
    req: &Request,
    tmp: &Path,
    ctl: &AtomicU8,
    killer: &Mutex<Option<Killer>>,
    inner: &Mutex<Option<Arc<AtomicU8>>>,
    notify: &Notify,
) -> Result<Option<String>, String> {
    // Les adresses des flux expirent : après un redémarrage (ou une reprise), on relit la page.
    let (choice, title, vid) = match &req.choice {
        Some(c) if !c.0.streams.is_empty() => c.clone(),
        Some(_) => return Ok(None),
        None => match probe_once(&req.url, &req.referer) {
            Ok(info) => match info.choices.into_iter().find(|c| c.format == req.format && c.item == req.item && !c.audio) {
                Some(c) => (c, info.title, info.id),
                None => return Ok(None),
            },
            Err(_) => return Ok(None),
        },
    };
    if choice.streams.is_empty() || choice.streams.len() > 2 || !media_ext(&choice.ext) {
        return Ok(None);
    }
    let total: u64 = choice.streams.iter().map(|s| s.size).sum();
    let mut files = Vec::new();
    let mut base = 0u64;
    for (i, st) in choice.streams.iter().enumerate() {
        if ctl.load(Ordering::Relaxed) != RUN {
            return Err(String::new());
        }
        let path = tmp.join(format!("stream{i}.{}", st.ext)).display().to_string();
        let done = std::fs::metadata(&path).map(|m| m.len() == st.size).unwrap_or(false) && !crate::accel::has_resume(&path);
        if !done {
            let _ = std::fs::remove_file(&path);
            let areq = crate::accel::Request {
                id: req.id,
                path: path.clone(),
                referrer: req.referer.clone(),
                user_agent: st.user_agent.clone(),
                cookies: String::new(),
                connections: req.connections,
                probe: crate::accel::Probe { url: st.url.clone(), total: st.size, etag: String::new(), last_modified: String::new(), same_host: false },
                max_chunk: CHUNK,
            };
            let c = Arc::new(AtomicU8::new(ctl.load(Ordering::Relaxed)));
            *inner.lock().unwrap() = Some(c.clone());
            let outer = notify.clone();
            let off = base;
            let fwd: Notify = Arc::new(move |id, u| {
                if let Update::Progress { received, speed, connections, parts, .. } = u {
                    let parts = parts.into_iter().map(|(a, p, e)| (a + off, p + off, e + off)).collect();
                    outer(id, Update::Progress { received: off + received, total, speed, connections, parts });
                }
            });
            let res = crate::accel::run_blocking(areq, crate::accel::load_resume(&path), c, &fwd);
            *inner.lock().unwrap() = None;
            match res {
                Update::Done(_) => {}
                Update::Paused | Update::Canceled if ctl.load(Ordering::Relaxed) != RUN => return Err(String::new()),
                _ => return Ok(None),
            }
        }
        files.push(path);
        base += st.size;
    }
    // Assemblage (copie des flux, sans réencodage).
    notify(req.id, Update::Progress { received: total, total, speed: 0, connections: 0, parts: vec![] });
    let name = file_name(&title, false);
    let stem = name.strip_suffix(".mp4").unwrap_or(&name);
    let stem = if vid.is_empty() { stem.to_string() } else { format!("{stem} [{vid}]") };
    let merged = tmp.join(format!("merged.{}", choice.ext));
    let _ = std::fs::remove_file(&merged);
    if files.len() == 1 {
        std::fs::rename(&files[0], &merged).map_err(|e| e.to_string())?;
    } else {
        let mut c = ffmpeg_command();
        c.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
        c.arg("-i").arg(&files[0]).arg("-i").arg(&files[1]);
        c.args(["-map", "0:v:0", "-map", "1:a:0", "-c", "copy"]);
        if choice.ext == "mp4" {
            c.args(["-movflags", "+faststart"]);
        }
        c.arg(&merged);
        let mut p = Proc::spawn(c)?;
        *killer.lock().unwrap() = Some(p.killer());
        let mut err = String::new();
        if let Some(mut e) = p.child.stderr.take() {
            let mut b = Vec::new();
            let _ = e.by_ref().take(64 << 10).read_to_end(&mut b);
            err = String::from_utf8_lossy(&b).into_owned();
        }
        let ok = p.child.wait().map(|s| s.success()).unwrap_or(false);
        *killer.lock().unwrap() = None;
        drop(p);
        if ctl.load(Ordering::Relaxed) != RUN {
            return Err(String::new());
        }
        if !ok || !merged.is_file() {
            let e = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("FFmpeg").trim();
            return Err(e.chars().take(220).collect());
        }
    }
    let fin = free_path(&req.dir, &stem, &choice.ext);
    std::fs::rename(&merged, &fin).map_err(|e| e.to_string())?;
    clear_streams(tmp);
    let fin = fin.display().to_string();
    crate::threats::check_file(&fin, &req.url, "")?;
    Ok(Some(fin))
}

/// FFmpeg de Lynxi (Windows) ou du système.
fn ffmpeg_command() -> Command {
    #[cfg(windows)]
    let mut c = Command::new(dir().join("ffmpeg.exe"));
    #[cfg(not(windows))]
    let mut c = Command::new(which("ffmpeg").unwrap_or_else(|| PathBuf::from("ffmpeg")));
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

/// « titre.mp4 », sinon « titre (1).mp4 »…
fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let p = dir.join(format!("{stem}.{ext}"));
    if !p.exists() {
        return p;
    }
    (1..1000).map(|i| dir.join(format!("{stem} ({i}).{ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

/// Dossier caché (Windows) : les morceaux en cours n'encombrent pas le dossier Téléchargements.
fn hide(p: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = SetFileAttributesW(windows::core::PCWSTR(w.as_ptr()), FILE_ATTRIBUTE_HIDDEN);
        }
    }
    #[cfg(not(windows))]
    let _ = p;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_permises() {
        for ok in ["mp4", "webm", "MKV", "m4a", "opus"] {
            assert!(media_ext(ok), "{ok}");
        }
        for bad in ["exe", "bat", "hta", "lnk", "scr", "js", "mp4.exe", "", "html"] {
            assert!(!media_ext(bad), "{bad}");
        }
        // Un format à l'extension dangereuse n'est jamais téléchargé directement.
        let f = serde_json::json!({ "url": "https://v.example/x", "filesize": 10, "ext": "exe", "protocol": "https" });
        assert!(stream_of(&f).is_none());
    }

    const SUMS: &[u8] = include_bytes!("../tests/data/yt-dlp-SHA2-256SUMS");
    const SIG: &[u8] = include_bytes!("../tests/data/yt-dlp-SHA2-256SUMS.sig");

    #[test]
    fn signature_ytdlp() {
        assert!(verify_signature(SUMS, SIG));
        // Un seul octet changé : refusé.
        let mut bad = SUMS.to_vec();
        bad[10] ^= 1;
        assert!(!verify_signature(&bad, SIG));
        let mut badsig = SIG.to_vec();
        let n = badsig.len();
        badsig[n - 5] ^= 1;
        assert!(!verify_signature(SUMS, &badsig));
        assert!(!verify_signature(SUMS, &[]));
        assert!(!verify_signature(SUMS, &SIG[..40]));
    }

    #[test]
    fn empreinte_dans_la_liste() {
        let sums = String::from_utf8_lossy(SUMS);
        let h = sum_for(&sums, "yt-dlp.exe").unwrap();
        assert_eq!(h.len(), 64);
        assert_ne!(Some(h), sum_for(&sums, "yt-dlp_x86.exe"));
        assert_eq!(sum_for(&sums, "absent.exe"), None);
    }

    #[test]
    fn nom_de_fichier() {
        assert_eq!(file_name("A/B: c?", false), "A_B_ c_.mp4");
        assert_eq!(file_name("  ", true), "video.mp3");
        assert_eq!(file_name("con", false), "_con.mp4");
        assert_eq!(file_name("NUL.txt", false), "_NUL.txt.mp4");
        assert_eq!(file_name("COM1", true), "_COM1.mp3");
        assert_eq!(file_name("Console", false), "Console.mp4");
        assert_eq!(file_name("Fin...", false), "Fin.mp4");
    }

    /// Titres réels difficiles : chaque nom doit pouvoir être créé sur le disque.
    #[test]
    fn noms_valides_sur_le_disque() {
        let dir = std::env::temp_dir().join(format!("lynxi-noms-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let long = "é".repeat(400);
        let emoji = "🎵".repeat(200);
        let titles = [
            "QUI CONNAÎT ça ? | Clip officiel *HD*",
            "Ελληνικά — 日本語 — العربية — 🎵🔥",
            "a\tb\nc\u{7}",
            "Fin. . .",
            "CON",
            "lpt9",
            "\"guillemets\" <balises> C:\\chemin/avec:deux-points",
            long.as_str(),
            emoji.as_str(),
        ];
        for t in titles {
            for audio in [false, true] {
                let name = file_name(t, audio);
                assert!(name.encode_utf16().count() <= 154, "{name}");
                // Ailleurs que sous Windows, la limite est de 255 octets (pas de caractères).
                if !cfg!(windows) && name.len() > 255 {
                    continue;
                }
                let p = free_path(&dir, name.rsplit_once('.').unwrap().0, if audio { "mp3" } else { "mp4" });
                std::fs::write(&p, b"x").unwrap_or_else(|e| panic!("{name} : {e}"));
                assert!(p.is_file(), "{name}");
            }
        }
        // Même titre deux fois : « (1) ».
        let p = free_path(&dir, "CON_ç", "mp4");
        std::fs::write(&p, b"x").unwrap();
        assert!(free_path(&dir, "CON_ç", "mp4").ends_with("CON_ç (1).mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Chemin complet d'une vidéo téléchargée par Lynxi (plusieurs connexions) avec un titre
    /// accentué : le fichier final porte le titre et l'identifiant, et le dossier temporaire est vidé.
    #[test]
    fn video_acceleree_titre_accentue() {
        let data: Arc<Vec<u8>> = Arc::new((0..(3u32 << 20) + 11).map(|i| (i.wrapping_mul(131) >> 5) as u8).collect());
        let (addr, log) = crate::accel::tests::server(data.clone(), None);
        let dir = std::env::temp_dir().join(format!("lynxi-video-é-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let tmp = temp_dir(&dir, 5);
        std::fs::create_dir_all(&tmp).unwrap();
        let st = Stream { url: format!("{addr}/file"), size: data.len() as u64, ext: "m4a".into(), user_agent: "UA".into() };
        let choice = Choice {
            label: "720p".into(),
            height: 720,
            fps: 30,
            hdr: false,
            codec: "H.264".into(),
            size: st.size,
            format: "136+140/b".into(),
            audio: false,
            streams: vec![st],
            ext: "mp4".into(),
            item: 0,
        };
        let title = "QUI CONNAÎT ça ? — 日本語 🎵".to_string();
        let req = Request {
            id: 5,
            url: "https://www.youtube.com/watch?v=abc".into(),
            referer: String::new(),
            name: String::new(),
            item: 0,
            dir: dir.clone(),
            format: choice.format.clone(),
            audio: false,
            size: choice.size,
            limit: 0,
            connections: 3,
            choice: Some((choice, title, "abc".into())),
        };
        let (ctl, killer, inner) = (AtomicU8::new(RUN), Mutex::new(None), Mutex::new(None));
        let last = Arc::new(Mutex::new(0u64));
        let last2 = last.clone();
        let notify: Notify = Arc::new(move |_, u| {
            if let Update::Progress { received, total, .. } = u {
                assert!(received <= total);
                *last2.lock().unwrap() = received;
            }
        });
        let fin = run_accelerated(&req, &tmp, &ctl, &killer, &inner, &notify).unwrap().expect("pas de fichier");
        assert_eq!(fin, dir.join("QUI CONNAÎT ça _ — 日本語 🎵 [abc].mp4").display().to_string());
        assert!(std::fs::read(&fin).unwrap() == *data);
        assert_eq!(*last.lock().unwrap(), data.len() as u64);
        assert!(log.lock().unwrap().len() >= 3);
        // Seuls les flux sont effacés (le dossier lui-même est retiré par `discard`).
        assert!(!std::fs::read_dir(&tmp).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("stream")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adresses() {
        assert!(allowed_url("https://www.youtube.com/watch?v=abc"));
        assert!(!allowed_url("file:///C:/Windows/win.ini"));
        assert!(!allowed_url("--exec calc"));
        assert!(!allowed_url("https://a b"));
    }

    #[test]
    fn adresses_youtube() {
        let v = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        assert_eq!(clean_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL123&index=4"), v);
        assert_eq!(clean_url("https://m.youtube.com/watch?list=RDabc&v=dQw4w9WgXcQ&start_radio=1#t=3"), v);
        assert_eq!(clean_url("https://youtu.be/dQw4w9WgXcQ?si=xyz"), v);
        assert_eq!(clean_url("https://www.youtube.com/playlist?list=PL123"), "https://www.youtube.com/playlist?list=PL123");
        assert_eq!(clean_url("https://vimeo.com/123?x=1"), "https://vimeo.com/123?x=1");
        assert_eq!(clean_url("https://www.youtube.com/watch?v=a%20b"), "https://www.youtube.com/watch?v=a%20b");
    }

    #[test]
    fn progression() {
        assert_eq!(parse_progress("[lynxi] 100 1000 NA 50.5"), Some((100, 1000, 50)));
        assert_eq!(parse_progress("[lynxi] 100 NA 2000 NA"), Some((100, 2000, 0)));
        assert_eq!(parse_progress("autre"), None);
    }

    #[test]
    fn sortie_pas_en_utf8() {
        // « QUI CONNAÎT » écrit en Windows-1252 : la lecture continue après la ligne illisible.
        let out: &[u8] = b"[lynxi] 1 2 NA 3\r\n[lynxi-file] abc|C:\\QUI CONNA\xceT [abc].mp4\r\n[lynxi] 4 5 NA 6\n";
        let lines: Vec<String> = lossy_lines(out).collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[1].starts_with("[lynxi-file] abc|C:\\QUI CONNA"));
        assert_eq!(lines[2], "[lynxi] 4 5 NA 6");
        let dir = std::env::temp_dir().join(format!("lynxi-find-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("QUI CONNAÎT [abc].mp4"), b"x").unwrap();
        std::fs::write(dir.join("autre [abd].mp4"), b"x").unwrap();
        assert_eq!(find_by_id(&dir, "abc", false), Some(dir.join("QUI CONNAÎT [abc].mp4").display().to_string()));
        assert_eq!(find_by_id(&dir, "abc", true), None);
        assert_eq!(find_by_id(&dir, "../x", false), None);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(error_line("[download] x\n[lynxi-pp] MoveFiles\n"), "[download] x");
    }

    #[test]
    fn erreur() {
        let e = "WARNING: x\nERROR: [youtube] abc: Video unavailable. This video is private\n";
        assert_eq!(error_line(e), "[youtube] abc: Video unavailable. This video is private");
    }

    #[test]
    fn qualites() {
        let info = serde_json::json!({
            "duration": 100.0,
            "formats": [
                { "format_id": "sb0", "vcodec": "none", "acodec": "none", "protocol": "mhtml", "ext": "mhtml" },
                { "format_id": "139", "vcodec": "none", "acodec": "mp4a.40.5", "ext": "m4a", "filesize": 1000, "protocol": "https" },
                { "format_id": "140", "vcodec": "none", "acodec": "mp4a.40.2", "ext": "m4a", "filesize": 2000, "protocol": "https", "url": "https://v.example/140" },
                { "format_id": "251", "vcodec": "none", "acodec": "opus", "ext": "webm", "filesize": 2100, "protocol": "https" },
                { "format_id": "18", "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "height": 360, "fps": 30, "ext": "mp4", "filesize": 5000, "protocol": "https" },
                { "format_id": "136", "vcodec": "avc1.4d401f", "acodec": "none", "height": 720, "fps": 30, "ext": "mp4", "filesize": 8000, "protocol": "https" },
                { "format_id": "137", "vcodec": "avc1.640028", "acodec": "none", "height": 1080, "fps": 30, "ext": "mp4", "filesize": 20000, "protocol": "https", "url": "https://v.example/137", "http_headers": { "User-Agent": "UA" } },
                { "format_id": "136b", "vcodec": "avc1.4d401f", "acodec": "none", "height": 720, "fps": 30, "ext": "mp4", "filesize": 8000, "protocol": "m3u8_native", "url": "https://v.example/136b" },
                { "format_id": "248", "vcodec": "vp9", "acodec": "none", "height": 1080, "fps": 30, "ext": "webm", "filesize": 18000, "protocol": "https" },
                { "format_id": "303", "vcodec": "vp9", "acodec": "none", "height": 1080, "fps": 60, "ext": "webm", "filesize": 30000, "protocol": "https" },
                { "format_id": "701", "vcodec": "av01.0.13M.10.0.110.09.16.09.0", "acodec": "none", "height": 2160, "fps": 60, "dynamic_range": "HDR10", "ext": "mp4", "filesize_approx": 90000, "protocol": "https" },
                { "format_id": "401", "vcodec": "av01.0.12M.08", "acodec": "none", "height": 2160, "fps": 60, "dynamic_range": "SDR", "ext": "mp4", "filesize": 80000, "protocol": "https" },
                { "format_id": "drm1", "vcodec": "avc1", "acodec": "none", "height": 4320, "has_drm": true, "protocol": "https" }
            ]
        });
        let c = choices(&info);
        let labels: Vec<&str> = c.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["2160p60", "2160p60 HDR", "1080p60", "1080p", "720p", "360p", ""]);
        // Meilleure image de chaque hauteur (la dernière dans l'ordre de yt-dlp), avec le son AAC.
        assert!(c[0].format.starts_with("401+140/"));
        assert!(c[1].format.starts_with("701+140/"));
        assert_eq!(c[1].codec, "AV1");
        assert!(c[3].format.starts_with("248+140/"));
        assert_eq!(c[3].size, 20000);
        // VP9 (248) : flux sans adresse, yt-dlp s'en chargera ; conteneur MKV (VP9 + AAC).
        assert!(c[3].streams.is_empty());
        assert_eq!(c[3].ext, "mkv");
        // Flux https de taille exacte : téléchargés par Lynxi en plusieurs connexions.
        let f137 = info["formats"].as_array().unwrap().iter().find(|f| f["format_id"] == "137").unwrap();
        let st = stream_of(f137).unwrap();
        assert_eq!((st.size, st.ext.as_str(), st.user_agent.as_str()), (20000, "mp4", "UA"));
        assert!(stream_of(&info["formats"][7]).is_none()); // m3u8
        assert_eq!(merged_ext("avc1.640028", "mp4a.40.2"), "mp4");
        assert_eq!(merged_ext("vp9", "opus"), "mkv");
        // Format avec image et son ensemble : pas de son à ajouter.
        assert!(c[5].format.starts_with("18/"));
        assert!(c[6].audio);
        assert_eq!(c[6].size, 2100);
    }

    #[test]
    fn zip() {
        let dir = std::env::temp_dir().join(format!("lynxi-zip-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        // Archive faite à la main : un fichier compressé (deflate) et un fichier stocké tel quel.
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8 ^ (i / 997) as u8).collect();
        let deflated = miniz_oxide::deflate::compress_to_vec(&data, 6);
        let crc = 0u32; // non vérifié par Lynxi : l'empreinte SHA-256 du fichier l'est
        let mut z = Vec::new();
        let mut cd = Vec::new();
        for (name, method, body) in [("a/bin/x.exe", 8u16, &deflated), ("b.txt", 0u16, &data)] {
            let off = z.len() as u32;
            z.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 20, 0, 0, 0]);
            z.extend_from_slice(&method.to_le_bytes());
            z.extend_from_slice(&[0; 4]);
            z.extend_from_slice(&crc.to_le_bytes());
            z.extend_from_slice(&(body.len() as u32).to_le_bytes());
            z.extend_from_slice(&(data.len() as u32).to_le_bytes());
            z.extend_from_slice(&(name.len() as u16).to_le_bytes());
            z.extend_from_slice(&3u16.to_le_bytes());
            z.extend_from_slice(name.as_bytes());
            z.extend_from_slice(b"xyz");
            z.extend_from_slice(body);
            cd.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 0, 0]);
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&[0; 4]);
            cd.extend_from_slice(&crc.to_le_bytes());
            cd.extend_from_slice(&(body.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0; 12]);
            cd.extend_from_slice(&off.to_le_bytes());
            cd.extend_from_slice(name.as_bytes());
        }
        let cd_off = z.len() as u32;
        z.extend_from_slice(&cd);
        z.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 2, 0, 2, 0]);
        z.extend_from_slice(&(cd.len() as u32).to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        let zp = dir.join("t.zip");
        std::fs::write(&zp, &z).unwrap();
        let want = hex(&Sha256::digest(&data));
        for name in ["a/bin/x.exe", "b.txt"] {
            let out = dir.join("out");
            assert_eq!(unzip_one(&zp, name, &out).unwrap(), want);
            assert_eq!(std::fs::read(&out).unwrap(), data);
        }
        assert!(unzip_one(&zp, "absent", &dir.join("out")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Une page (ou un message) avec quelques vidéos propose chacune ; une vraie liste de lecture est refusée.
    #[test]
    fn plusieurs_videos() {
        let f = |id: &str| serde_json::json!({ "id": id, "title": id, "formats": [{ "format_id": "http-1", "vcodec": "avc1", "acodec": "mp4a", "height": 720, "ext": "mp4" }] });
        let list = |n: usize| serde_json::json!({ "_type": "playlist", "title": "Message", "entries": (0..n).map(|i| f(&format!("v{i}"))).collect::<Vec<_>>() });
        let one = read_info(&list(1), "https://a.fr/1", "").unwrap();
        assert!(!one.several && one.title == "v0" && one.choices.iter().all(|c| c.item == 1));
        let two = read_info(&list(2), "https://a.fr/1", "").unwrap();
        assert!(two.several && two.title == "Message");
        assert_eq!(two.choices.iter().map(|c| c.item).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(read_info(&list(MAX_ITEMS + 1), "https://a.fr/1", "").unwrap_err(), "playlist");
        let mut yt = list(2);
        yt["extractor_key"] = "YoutubeTab".into();
        assert_eq!(read_info(&yt, "https://a.fr/1", "").unwrap_err(), "playlist");
    }

    /// Des identifiants de format inhabituels ne font plus disparaître la vidéo.
    #[test]
    fn formats_aux_noms_speciaux() {
        let v = serde_json::json!({ "formats": [
            { "format_id": "audio_eng=128000", "vcodec": "none", "acodec": "mp4a", "ext": "m4a" },
            { "format_id": "video=4000000", "vcodec": "avc1", "acodec": "none", "height": 1080, "ext": "mp4" } ] });
        let c = &choices(&v)[0];
        assert_eq!((c.height, c.format.as_str()), (1080, "bv*[height=1080]+ba/bv*[height<=1080]+ba/b[height<=1080]/b"));
    }

    #[test]
    fn flux_de_l_onglet() {
        let tab = 987_654;
        saw_request(tab, "https://v.fr/1234567890/a.m3u8?t=1", "https://a.fr/");
        saw_request(tab, "https://v.fr/9999999999/b.M3U8", "https://a.fr/");
        saw_request(tab, "https://v.fr/9999999999/b.M3U8", "https://a.fr/");
        saw_request(tab, "https://v.fr/seg1.ts", "https://a.fr/");
        saw_request(tab, "file:///C:/x.m3u8", "https://a.fr/");
        assert_eq!(media_for(tab, "", false).len(), 2);
        // Dans un fil, seulement le flux qui a le même numéro que l'image de la vidéo.
        assert_eq!(media_for(tab, "https://img.fr/9999999999/img/x.jpg", true)[0].url, "https://v.fr/9999999999/b.M3U8");
        assert!(media_for(tab, "https://img.fr/5555555555/x.jpg", true).is_empty());
        forget_media(tab);
        assert!(media_for(tab, "", false).is_empty());
    }
}
