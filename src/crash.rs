//! Rapport de plantage : si Lynxi se ferme à cause d'une erreur, la cause est notée dans
//! `crash.log` (dossier du profil). Au lancement suivant, Lynxi propose de la signaler.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static FILE: OnceLock<PathBuf> = OnceLock::new();

fn write(text: &str) {
    let Some(path) = FILE.get() else { return };
    // Le fichier reste petit : on repart de zéro au-delà de 64 Ko.
    let append = std::fs::metadata(path).map(|m| m.len() < 64 * 1024).unwrap_or(false);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(path);
    if let Ok(mut f) = file {
        let _ = writeln!(
            f,
            "[{}] Lynxi {} ({}) : {text}",
            crate::store::now(),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        );
    }
}

/// Dernier onglet fermé : noté avec l'arrêt du moteur s'il vient juste après.
static TAB_CLOSED: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

pub fn tab_closed() {
    if let Ok(mut t) = TAB_CLOSED.lock() {
        *t = Some(std::time::Instant::now());
    }
}

/// Arrêt d'un processus du moteur WebView2 : Lynxi continue, la cause est seulement notée dans `engine.log`
/// (ni page visitée, ni dossier).
#[cfg(windows)]
pub fn engine(text: &str) {
    let closed = TAB_CLOSED.lock().ok().and_then(|t| *t).map(|t| t.elapsed().as_millis()).filter(|ms| *ms < 10_000);
    let text = match closed {
        Some(ms) => format!("{text}, {ms} ms après la fermeture d'un onglet"),
        None => text.to_string(),
    };
    eprintln!("moteur : {text}");
    let Some(path) = FILE.get().map(|f| f.with_file_name("engine.log")) else { return };
    let append = std::fs::metadata(&path).map(|m| m.len() < 64 * 1024).unwrap_or(false);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(append).truncate(!append).open(path) {
        let _ = writeln!(f, "[{}] Lynxi {} : {text}", crate::store::now(), env!("CARGO_PKG_VERSION"));
    }
}

/// Active le rapport de plantage (erreurs de Lynxi, et sous Windows les plantages natifs).
pub fn install(dir: &Path) {
    let _ = FILE.set(dir.join("crash.log"));
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        write(&format!("erreur « {msg} » à {at}"));
        default(info);
    }));
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
        unsafe extern "system" fn filter(info: *const EXCEPTION_POINTERS) -> i32 {
            let (code, addr) = info
                .as_ref()
                .and_then(|i| i.ExceptionRecord.as_ref())
                .map(|r| (r.ExceptionCode.0 as u32, r.ExceptionAddress as usize))
                .unwrap_or((0, 0));
            // Adresse relative au début de lynxi.exe (pour retrouver l'endroit dans le code).
            let base = windows::Win32::System::LibraryLoader::GetModuleHandleW(None).map(|h| h.0 as usize).unwrap_or(0);
            let rel = if addr >= base && base != 0 { format!("lynxi+0x{:x}", addr - base) } else { format!("0x{addr:x}") };
            write(&format!("plantage natif 0x{code:08x} à {rel}"));
            0 // EXCEPTION_CONTINUE_SEARCH : Windows termine le programme comme d'habitude.
        }
        SetUnhandledExceptionFilter(Some(filter));
    }
}

/// Plantage de la dernière fois (s'il y en a un), qui est alors mis de côté dans
/// `crash-previous.log` (on peut encore le voir et l'envoyer depuis les Paramètres).
pub fn take_report(dir: &Path) -> Option<String> {
    let path = dir.join("crash.log");
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::rename(&path, dir.join("crash-previous.log"));
    tail(&text)
}

/// Les 5 dernières lignes non vides.
fn tail(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    (!tail.is_empty()).then_some(tail)
}

/// Version de Windows (« 23H2, build 22631 »), lue dans le registre.
#[cfg(windows)]
fn windows_version() -> String {
    use windows_core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let read = |name: PCWSTR| {
        let mut buf = [0u16; 64];
        let mut size = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                Some(&mut size),
            )
        };
        if r.is_err() {
            return String::new();
        }
        let len = (size as usize / 2).saturating_sub(1).min(buf.len());
        String::from_utf16_lossy(&buf[..len])
    };
    let (display, build) = (read(w!("DisplayVersion")), read(w!("CurrentBuild")));
    let build: u32 = build.parse().unwrap_or(0);
    // Windows 11 se présente encore comme « Windows 10 » : on le reconnaît à son numéro de build.
    let name = if build >= 22000 { "Windows 11" } else { "Windows 10" };
    format!("{name} {display} (build {build})")
}

const ENGINE: &str = if cfg!(windows) { "WebView2" } else { "WebKit" };

#[cfg(not(windows))]
fn windows_version() -> String {
    let run = |cmd: &str, args: &[&str]| {
        let out = std::process::Command::new(cmd).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|t| !t.is_empty())
    };
    if cfg!(target_os = "macos") {
        return format!("macOS {}", run("sw_vers", &["-productVersion"]).unwrap_or_default());
    }
    let text = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = text.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_string());
    format!("{} {}", name.unwrap_or_else(|| "Linux".into()), std::env::var("XDG_SESSION_TYPE").unwrap_or_default())
}

/// Rapport complet : versions (Lynxi, Windows, WebView2), langue, le dernier plantage et les derniers arrêts du moteur.
/// Il ne contient rien de personnel (ni pages visitées, ni nom d'utilisateur, ni dossiers).
pub fn report(dir: &Path, lang: &str) -> String {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).ok().and_then(|t| tail(&t));
    let crash = read("crash-previous.log");
    let engine = read("engine.log").map(|t| format!("\n\n{ENGINE} stopped:\n{t}")).unwrap_or_default();
    format!(
        "Lynxi {}\n{} {}\n{ENGINE} {}\nLanguage: {lang}\n\n{}{engine}",
        env!("CARGO_PKG_VERSION"),
        windows_version(),
        std::env::consts::ARCH,
        wry::webview_version().unwrap_or_else(|_| "?".into()),
        crash.unwrap_or_else(|| "No crash recorded.".into())
    )
}

/// Lien « nouveau signalement » sur GitHub, déjà rempli avec le rapport.
pub fn issue_url(report: &str) -> String {
    let body = format!("**What I was doing when the problem happened:**\n\n(describe it here)\n\n**Report:**\n```\n{report}\n```\n");
    format!(
        "https://github.com/{}/issues/new?title={}&body={}",
        crate::update::REPO,
        crate::url_encode(&format!("Problem in Lynxi {}", env!("CARGO_PKG_VERSION"))),
        crate::url_encode(&body)
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn rapport() {
        let dir = std::env::temp_dir().join(format!("lynxi-crash-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        assert!(super::report(&dir, "fr").contains("No crash recorded."));
        std::fs::write(dir.join("crash.log"), "a\n\nb\n").unwrap();
        assert_eq!(super::take_report(&dir).as_deref(), Some("a\nb"));
        assert!(!dir.join("crash.log").exists());
        let r = super::report(&dir, "en");
        assert!(!r.contains(" stopped"));
        std::fs::write(dir.join("engine.log"), "arrêt\n").unwrap();
        assert!(super::report(&dir, "en").ends_with(&format!("{} stopped:\narrêt", super::ENGINE)));
        assert!(r.contains("a\nb") && r.contains(env!("CARGO_PKG_VERSION")));
        assert!(super::issue_url(&r).starts_with("https://github.com/"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
