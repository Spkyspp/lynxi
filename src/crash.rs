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

/// Rapport de la dernière fois (s'il y en a un), qui est alors mis de côté.
pub fn take_report(dir: &Path) -> Option<String> {
    let path = dir.join("crash.log");
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::rename(&path, dir.join("crash-previous.log"));
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(5)..].join("\n");
    (!tail.is_empty()).then_some(tail)
}

/// Lien « nouveau signalement » sur GitHub, déjà rempli avec le rapport.
pub fn issue_url(report: &str) -> String {
    let body = format!(
        "**What I was doing when Lynxi closed:**\n\n(describe it here)\n\n**Crash report:**\n```\n{report}\n```\n\nWindows: {}\n",
        std::env::consts::ARCH
    );
    format!(
        "https://github.com/{}/issues/new?title={}&body={}",
        crate::update::REPO,
        crate::url_encode(&format!("Crash in Lynxi {}", env!("CARGO_PKG_VERSION"))),
        crate::url_encode(&body)
    )
}
