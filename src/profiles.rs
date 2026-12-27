// Profils (perso, travail…) : chacun a ses favoris, son historique, ses mots de passe,
// ses cookies et ses extensions, dans son propre dossier. Chaque profil s'ouvre dans sa
// propre fenêtre (un processus Lynxi par profil).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Identifiant du profil de base (dossier principal de Lynxi).
pub const DEFAULT: &str = "default";
/// Couleurs proposées pour les profils.
pub const COLORS: &[&str] = &["#f58a3b", "#4d8ff7", "#3fb56b", "#a77bf3", "#f06ba8", "#2bb8c9", "#ee5a52", "#f5b400"];

#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub color: String,
}

static CURRENT: OnceLock<String> = OnceLock::new();
/// Verrou du profil ouvert (gardé jusqu'à la fermeture).
static LOCK: OnceLock<std::fs::File> = OnceLock::new();

/// Profil choisi au lancement (--profile=ID).
pub fn init_from_args() {
    let id = std::env::args()
        .find_map(|a| a.strip_prefix("--profile=").map(str::to_string))
        .filter(|id| valid_id(id))
        .unwrap_or_else(|| DEFAULT.to_string());
    let _ = CURRENT.set(id);
}

pub fn current() -> &'static str {
    CURRENT.get().map(String::as_str).unwrap_or(DEFAULT)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Dossier d'un profil (le profil de base utilise le dossier principal).
pub fn dir_of(base: &Path, id: &str) -> PathBuf {
    if id == DEFAULT { base.to_path_buf() } else { base.join("profiles").join(id) }
}

/// Empêche d'ouvrir deux fois le même profil (leurs données se mélangeraient).
/// Renvoie false si le profil est déjà ouvert dans une autre fenêtre.
pub fn lock(dir: &Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let Ok(f) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lynxi.lock")) else { return true };
    match f.try_lock() {
        Ok(()) => {
            let _ = LOCK.set(f);
            true
        }
        Err(std::fs::TryLockError::WouldBlock) => false,
        Err(_) => true,
    }
}

pub fn list(base: &Path) -> Vec<Profile> {
    let mut v: Vec<Profile> = crate::store::read_data(&base.join("profiles.json"))
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    if !v.iter().any(|p| p.id == DEFAULT) {
        v.insert(0, Profile { id: DEFAULT.into(), name: "Personnel".into(), color: COLORS[0].into() });
    }
    v
}

fn save(base: &Path, list: &[Profile]) {
    if let Ok(b) = serde_json::to_vec_pretty(list) {
        let _ = crate::store::write_atomic(&base.join("profiles.json"), &b);
    }
}

pub fn create(base: &Path, name: &str, color: &str) -> Profile {
    let mut list = list(base);
    // Deux profils créés dans la même seconde ne doivent pas partager le même dossier.
    let id = (crate::store::now()..).map(|n| format!("p{n}")).find(|id| !list.iter().any(|p| p.id == *id) && !dir_of(base, id).exists()).unwrap_or_default();
    let color = if COLORS.contains(&color) { color.to_string() } else { COLORS[list.len() % COLORS.len()].to_string() };
    let p = Profile { id, name: clean_name(name), color };
    list.push(p.clone());
    save(base, &list);
    p
}

pub fn update(base: &Path, id: &str, name: Option<&str>, color: Option<&str>) {
    let mut list = list(base);
    if let Some(p) = list.iter_mut().find(|p| p.id == id) {
        if let Some(n) = name {
            p.name = clean_name(n);
        }
        if let Some(c) = color.filter(|c| COLORS.contains(c)) {
            p.color = c.to_string();
        }
    }
    save(base, &list);
}

/// Supprime un profil et toutes ses données (impossible pour le profil de base ou un profil ouvert).
pub fn delete(base: &Path, id: &str) -> Result<(), String> {
    if id == DEFAULT || id == current() || !valid_id(id) {
        return Err("ce profil ne peut pas être supprimé".into());
    }
    let dir = dir_of(base, id);
    if dir.exists() && !lock_free(&dir) {
        return Err("ce profil est ouvert dans une autre fenêtre".into());
    }
    let _ = std::fs::remove_dir_all(&dir);
    let mut list = list(base);
    list.retain(|p| p.id != id);
    save(base, &list);
    Ok(())
}

fn lock_free(dir: &Path) -> bool {
    match std::fs::OpenOptions::new().write(true).open(dir.join("lynxi.lock")) {
        Ok(f) => f.try_lock().is_ok(),
        Err(_) => true,
    }
}

fn clean_name(name: &str) -> String {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(30).collect();
    if n.is_empty() { "Profil".into() } else { n }
}

/// Ouvre un profil dans une nouvelle fenêtre.
pub fn open(id: &str) -> Result<(), String> {
    if !valid_id(id) {
        return Err("profil inconnu".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe).arg(format!("--profile={id}")).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profils() {
        let base = std::env::temp_dir().join(format!("lynxi-prof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(list(&base).len(), 1);
        let p = create(&base, "  Travail  ", "#4d8ff7");
        assert_eq!(p.name, "Travail");
        update(&base, &p.id, Some("Boulot"), Some("#3fb56b"));
        let twin = create(&base, "Jumeau", "");
        assert_ne!(twin.id, p.id);
        assert!(delete(&base, &twin.id).is_ok());
        let l = list(&base);
        assert_eq!(l.len(), 2);
        assert_eq!(l[1].name, "Boulot");
        assert_eq!(dir_of(&base, &p.id), base.join("profiles").join(&p.id));
        assert!(delete(&base, DEFAULT).is_err());
        assert!(delete(&base, &p.id).is_ok());
        assert_eq!(list(&base).len(), 1);
        assert!(!valid_id("../x"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
