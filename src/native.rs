// Mac et Linux : ce qui est commun aux deux (le reste est dans mac.rs et linux.rs).

#[cfg(target_os = "linux")]
pub use crate::linux::*;
#[cfg(target_os = "macos")]
pub use crate::mac::*;

use std::path::{Path, PathBuf};

/// Efface les anciennes règles compilées par WebKit : une cinquantaine de Mo à chaque mise à jour des listes.
pub fn sweep_rules(dir: &Path, keep: &[crate::rules::RuleList]) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.strip_prefix("ContentRuleList-").is_some_and(|id| id.starts_with("lynxi-") && !keep.iter().any(|l| l.id == id)) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Dossier des images de l'utilisateur, puis Lynxi.
pub fn save_picture(png: &[u8]) -> Result<String, String> {
    let dir = user_dir("PICTURES", "Pictures").join("Lynxi");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("date").arg("+%Y-%m-%d %H-%M-%S").output().map_err(|e| e.to_string())?;
    let when = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let path = free_path(&dir, &format!("Lynxi {when}.png"));
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

/// Dossier de l'utilisateur (Téléchargements, Images…). Sous Linux, son nom suit la langue du bureau.
pub fn user_dir(xdg: &str, name: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    if cfg!(target_os = "linux") {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
        let text = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
        if let Some(d) = parse_user_dir(&text, xdg, &home) {
            return d;
        }
    }
    home.join(name)
}

/// Ligne « XDG_DOWNLOAD_DIR="$HOME/Téléchargements" » du fichier user-dirs.dirs.
fn parse_user_dir(text: &str, xdg: &str, home: &Path) -> Option<PathBuf> {
    let key = format!("XDG_{xdg}_DIR=");
    let v = text.lines().find_map(|l| l.trim().strip_prefix(&key))?.trim().trim_matches('"');
    match v.strip_prefix("$HOME") {
        // « $HOME/ » tout seul : dossier désactivé par l'utilisateur.
        Some(r) => Some(r.trim_matches('/')).filter(|r| !r.is_empty()).map(|r| home.join(r)),
        None => Some(PathBuf::from(v)).filter(|p| p.is_absolute()),
    }
}

/// Nom encore libre dans ce dossier : « rapport.pdf », puis « rapport (1).pdf »… Un téléchargement n'écrase jamais un fichier.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    // Le nom vient du site : seulement un nom, jamais un chemin, et pas de fichier caché.
    let name = Path::new(name).file_name().map(|n| n.to_string_lossy().trim_start_matches('.').to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "download".into());
    let path = Path::new(&name);
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (0..10_000)
        .map(|i| dir.join(if i == 0 { name.clone() } else { format!("{stem} ({i}){ext}") }))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| dir.join(format!("{stem}-{}{ext}", crate::random_token())))
}

/// Portable débranché ?
pub fn on_battery() -> bool {
    if cfg!(target_os = "macos") {
        return std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("'Battery Power'"));
    }
    let read = |p: &Path, f: &str| std::fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string();
    let all: Vec<PathBuf> = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().map(|e| e.path()).collect();
    // « Device » : la batterie d'une souris ou d'un casque, pas celle de l'ordinateur.
    all.iter().any(|p| read(p, "type") == "Battery" && read(p, "scope") != "Device" && read(p, "status") == "Discharging")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dossiers() {
        let text = "# commentaire\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\nXDG_PICTURES_DIR=\"/data/images\"\nXDG_MUSIC_DIR=\"$HOME/\"\n";
        let home = Path::new("/home/a");
        assert_eq!(parse_user_dir(text, "DOWNLOAD", home), Some(PathBuf::from("/home/a/Téléchargements")));
        assert_eq!(parse_user_dir(text, "PICTURES", home), Some(PathBuf::from("/data/images")));
        assert_eq!(parse_user_dir(text, "MUSIC", home), None);
        assert_eq!(parse_user_dir(text, "VIDEOS", home), None);
    }

    #[test]
    fn nom_libre() {
        let dir = std::env::temp_dir().join(format!("lynxi-free-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(free_path(&dir, "a.pdf"), dir.join("a.pdf"));
        std::fs::write(dir.join("a.pdf"), "x").unwrap();
        assert_eq!(free_path(&dir, "a.pdf"), dir.join("a (1).pdf"));
        assert_eq!(free_path(&dir, "../../.bashrc"), dir.join("bashrc"));
        assert_eq!(free_path(&dir, ""), dir.join("download"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
