// Données persistantes : réglages, favoris, historique, téléchargements.
// Tout est enregistré en JSON dans %LOCALAPPDATA%\Lynxi.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_HISTORY: usize = 3000;
const MAX_DOWNLOADS: usize = 200;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub engine: String,
    /// Mise en veille des onglets inactifs après ce nombre de minutes (0 = jamais).
    pub sleep_minutes: u32,
    /// Ajustements des valeurs par défaut déjà faits sur ces réglages (voir `adjust`).
    pub adjusted: u32,
    /// Mode économie de mémoire (moins de processus, services de fond coupés).
    pub eco: bool,
    /// Rouvrir les onglets de la dernière fois au démarrage.
    pub restore_session: bool,
    /// Suggestions du moteur de recherche dans la barre d'adresse.
    pub suggest: bool,
    /// Bloqueur de pubs et de traqueurs.
    pub adblock: bool,
    /// Sites sur lesquels le bloqueur est désactivé.
    pub adblock_allow: Vec<String>,
    /// Proposer d'enregistrer les mots de passe.
    pub passwords: bool,
    /// Remplissage automatique des formulaires (adresse, e-mail…).
    pub autofill: bool,
    /// Langue de l'interface : "auto" (celle du système) ou un code comme "en".
    pub language: String,
    /// Téléchargements accélérés (plusieurs connexions en même temps, idée de Prism).
    pub dl_accel: bool,
    /// Nombre de connexions par téléchargement accéléré (2 à 16).
    pub dl_connections: u32,
    /// Limite de vitesse des téléchargements accélérés en Kio/s (0 = sans limite).
    pub dl_limit_kb: u32,
    /// Thème : "warm", "black", "night" ou "light".
    pub theme: String,
    /// Couleur d'accent : "cyan", "orange", "green", "purple" ou "pink".
    pub accent: String,
    /// Afficher la barre de favoris sous la barre d'adresse.
    pub bookmarks_bar: bool,
    /// Barre de favoris : logos seulement, sans les noms.
    pub bar_icons_only: bool,
    /// Vidéo flottante (comme Opera GX) : bouton sur les vidéos, et la vidéo qui joue passe
    /// dans une petite fenêtre quand on change d'onglet.
    pub video_popout: bool,
    /// Afficher les favoris sous la recherche, sur la page Nouvel onglet.
    pub newtab_tiles: bool,
    /// Proposer de faire de Lynxi le navigateur par défaut (au démarrage).
    pub default_prompt: bool,
    /// Brouiller l'empreinte du navigateur (canvas, audio, WebGL…).
    pub fingerprint: bool,
    /// Conteneurs (comme dans Firefox) : chacun garde ses propres cookies et connexions.
    pub containers: Vec<Container>,
    /// Chercher les mises à jour une fois par jour.
    pub auto_update: bool,
    /// Gestes de la souris (clic droit maintenu + glisser). Désactivés par défaut
    /// (nouveau nom de réglage : l'ancien, activé par défaut jusqu'en 0.11, est ignoré).
    #[serde(rename = "mouse_gestures")]
    pub gestures: bool,
    /// Limiteur de mémoire (comme Opera GX) : maximum en Mo, 0 = sans limite.
    pub ram_limit_mb: u32,
    /// Effacer les cookies d'un site quand son dernier onglet est fermé (sauf `cookie_keep`).
    pub cookie_autodelete: bool,
    pub cookie_keep: Vec<String>,
    /// Sites pour lesquels on ne propose jamais d'enregistrer le mot de passe.
    pub pw_never: Vec<String>,
    /// Mode lecture : fond ("light", "sepia", "dark") et taille du texte.
    pub reader_theme: String,
    pub reader_size: u32,
    /// Onglets verticaux (dans une colonne à gauche).
    pub vertical_tabs: bool,

    // ----- Vie privée -----
    /// Protection contre le pistage de WebView2 : "strict", "balanced", "basic" ou "off".
    pub tracking: String,
    /// Bloquer les cookies tiers (redémarrage nécessaire).
    pub block_third_party_cookies: bool,
    /// Passer automatiquement les sites en HTTPS.
    pub https_only: bool,
    /// Bloquer les sites connus pour des virus ou des arnaques (listes comparées sur le PC).
    pub threats: bool,
    /// Retirer du presse-papiers les commandes piégées qu'un site y met.
    pub clipboard_guard: bool,
    /// Vérifier aussi les sites et les fichiers avec Microsoft SmartScreen (redémarrage nécessaire).
    pub smartscreen: bool,
    /// DNS sécurisé (DNS over HTTPS) : "off", "cloudflare", "quad9", "mullvad" ou "adguard" (redémarrage nécessaire).
    pub doh: String,
    /// Ne pas révéler l'adresse IP locale via WebRTC (redémarrage nécessaire).
    pub webrtc_protect: bool,
    /// Refuser automatiquement les bandeaux de cookies.
    pub cookie_banners: bool,
    /// Envoyer Global Privacy Control et Do Not Track.
    pub gpc: bool,
    /// Effacer cookies, cache et historique à la fermeture.
    pub clear_on_exit: bool,
    /// Autorisations données (ou refusées) aux sites : caméra, micro, position, notifications…
    pub site_perms: Vec<SitePerm>,
    /// Thème demandé aux sites : "auto", "light" ou "dark".
    pub color_scheme: String,
    /// Forcer le mode sombre sur tous les sites (redémarrage nécessaire).
    pub force_dark: bool,
    /// Décharger complètement les onglets inactifs après ce nombre de minutes (0 = jamais).
    pub discard_minutes: u32,
    /// Page de bienvenue déjà montrée.
    pub welcomed: bool,
    /// Zoom retenu par site (100 % = absent).
    pub site_zoom: HashMap<String, f64>,
    /// Raccourcis personnalisés : combinaison ("ctrl+shift+k") → action.
    pub shortcuts: HashMap<String, String>,
    /// Dossier de synchronisation ("" = désactivée).
    pub sync_dir: String,
    /// Date de la dernière synchronisation réussie.
    pub sync_last: u64,
    /// Afficher la barre du panneau latéral (à droite). Désactivé par défaut
    /// (nouveau nom de réglage : l'ancien, activé par défaut en 0.8, est ignoré).
    #[serde(rename = "side_panel")]
    pub panel_bar: bool,
    /// Sites du panneau latéral.
    pub panels: Vec<PanelSite>,
    /// Largeur du panneau ouvert.
    pub panel_width: f64,
    /// Ouvrir les PDF dans le lecteur de Lynxi (avec annotations).
    pub pdf_viewer: bool,

    // ----- Personnalisation (style Opera GX) -----
    /// Couleur d'accent libre (« #rrggbb », vide = couleur prédéfinie).
    pub accent_custom: String,
    /// Couleur de base du thème personnalisé.
    pub theme_custom: String,
    /// Coins : "round" ou "square".
    pub corners: String,
    /// Police de l'interface (voir theme::FONTS).
    pub ui_font: String,
    /// Sons de l'interface et leur volume (0 à 100).
    pub ui_sounds: bool,
    pub ui_volume: u32,
    /// Fond de la page Nouvel onglet : "", un fond prédéfini ou "custom" (image).
    pub wallpaper: String,
    /// Assombrissement du fond (0 à 80 %).
    pub wallpaper_dim: u32,
    /// Version de l'image de fond (pour recharger après un changement).
    pub wallpaper_ver: u64,
    /// CSS personnalisé appliqué à tous les sites (« mods »).
    pub custom_css: String,

    // ----- 0.17 -----
    /// Liens propres : retirer les paramètres de pistage (utm_*, fbclid…) et sauter les redirections.
    pub clean_links: bool,
    /// Lecture automatique des vidéos : "allow", "mute" (sans son seulement) ou "block".
    pub autoplay: String,
    /// Listes de filtres du bloqueur activées (voir filters::LISTS).
    pub filter_lists: Vec<String>,
    /// Filtres écrits par l'utilisateur (syntaxe Adblock Plus / uBlock), dont « Masquer cet élément ».
    pub user_filters: String,
    /// Sites toujours ouverts en mode lecture.
    pub reader_sites: Vec<String>,
    /// Ranger les onglets inactifs après ce nombre d'heures (0 = jamais).
    pub archive_hours: u32,
    /// Filtre d'écran : "", "warm", "gray" ou "contrast".
    pub screen_filter: String,
    /// Économie de batterie : sur batterie, les onglets s'endorment plus vite.
    pub battery_saver: bool,
    /// Recherche dans le texte des pages visitées (index local).
    pub history_fts: bool,
    /// Synchroniser aussi l'historique, la liste de lecture, les notes et les onglets ouverts.
    pub sync_more: bool,
}

/// Site gardé dans le panneau latéral (Discord, Spotify…).
#[derive(Serialize, Deserialize, Clone)]
pub struct PanelSite {
    pub id: u32,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
}

/// Choix de l'utilisateur pour une autorisation d'un site.
#[derive(Serialize, Deserialize, Clone)]
pub struct SitePerm {
    pub origin: String,
    pub kind: String,
    pub allow: bool,
}

/// Statistiques du rapport de confidentialité.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Privacy {
    /// Date de début des statistiques.
    pub since: u64,
    /// Pubs et traqueurs bloqués.
    pub blocked: u64,
    /// Bloqués par domaine.
    pub hosts: HashMap<String, u64>,
    /// Pages passées en HTTPS.
    pub upgrades: u64,
    /// Bandeaux de cookies refusés.
    pub banners: u64,
    /// Liens nettoyés (paramètres de pistage retirés, redirections sautées).
    pub cleaned: u64,
    /// Sites dangereux bloqués.
    pub threats: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            engine: "google".into(),
            sleep_minutes: 5,
            adjusted: 0,
            eco: true,
            restore_session: true,
            suggest: true,
            adblock: true,
            adblock_allow: Vec::new(),
            passwords: true,
            autofill: true,
            language: "auto".into(),
            theme: "warm".into(),
            accent: "cyan".into(),
            bookmarks_bar: true,
            bar_icons_only: false,
            video_popout: true,
            newtab_tiles: true,
            default_prompt: true,
            fingerprint: true,
            auto_update: true,
            gestures: false,
            ram_limit_mb: 0,
            dl_accel: true,
            dl_connections: 8,
            dl_limit_kb: 0,
            cookie_autodelete: false,
            cookie_keep: Vec::new(),
            containers: vec![
                Container { id: 1, name: "Personnel".into(), color: "#3b82f6".into() },
                Container { id: 2, name: "Travail".into(), color: "#f97316".into() },
                Container { id: 3, name: "Banque".into(), color: "#22c55e".into() },
                Container { id: 4, name: "Achats".into(), color: "#d946ef".into() },
            ],
            pw_never: Vec::new(),
            reader_theme: String::new(),
            reader_size: 20,
            vertical_tabs: false,
            tracking: "strict".into(),
            block_third_party_cookies: true,
            https_only: true,
            threats: true,
            clipboard_guard: true,
            smartscreen: false,
            doh: "quad9".into(),
            webrtc_protect: true,
            cookie_banners: true,
            gpc: true,
            clear_on_exit: false,
            site_perms: Vec::new(),
            color_scheme: "auto".into(),
            force_dark: false,
            discard_minutes: 60,
            welcomed: false,
            site_zoom: HashMap::new(),
            shortcuts: HashMap::new(),
            sync_dir: String::new(),
            sync_last: 0,
            panel_bar: false,
            panels: [
                ("https://chatgpt.com/", "ChatGPT"),
                ("https://discord.com/app", "Discord"),
                ("https://open.spotify.com/", "Spotify"),
                ("https://web.whatsapp.com/", "WhatsApp"),
            ]
            .iter()
            .enumerate()
            .map(|(i, (u, t))| PanelSite { id: i as u32 + 1, url: u.to_string(), title: t.to_string(), icon: String::new() })
            .collect(),
            panel_width: 420.0,
            pdf_viewer: true,
            accent_custom: String::new(),
            theme_custom: "#1b2a3a".into(),
            corners: "round".into(),
            ui_font: "system".into(),
            ui_sounds: false,
            ui_volume: 50,
            wallpaper: String::new(),
            wallpaper_dim: 30,
            wallpaper_ver: 0,
            custom_css: String::new(),
            clean_links: true,
            autoplay: "mute".into(),
            filter_lists: ["easylist", "easyprivacy", "ublock", "regional"].iter().map(|s| s.to_string()).collect(),
            user_filters: String::new(),
            reader_sites: Vec::new(),
            archive_hours: 0,
            screen_filter: String::new(),
            battery_saver: true,
            history_fts: false,
            sync_more: true,
        }
    }
}

impl Settings {
    /// Réglages enregistrés par une ancienne version : la mise en veille passe de 10 minutes (l'ancienne valeur par
    /// défaut) à 5, une seule fois. Un autre choix, ou 10 minutes choisies ensuite, reste.
    fn adjust(&mut self) {
        if self.adjusted < 1 && self.sleep_minutes == 10 {
            self.sleep_minutes = 5;
        }
        self.adjusted = 1;
    }

    /// Choix de confidentialité de l'installateur (None : pas demandé, la valeur par défaut reste).
    #[cfg(any(windows, test))]
    fn apply_setup(&mut self, suggest: Option<bool>, secure_dns: Option<bool>) {
        if suggest == Some(false) {
            self.suggest = false;
        }
        if secure_dns == Some(false) {
            self.doh = "off".into();
        }
    }
}

/// Article gardé dans la liste de lecture.
#[derive(Serialize, Deserialize, Clone)]
pub struct ReadingItem {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    pub time: u64,
    #[serde(default)]
    pub read: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub time: u64,
    #[serde(default)]
    pub icon: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub group: Option<u32>,
    #[serde(default)]
    pub container: Option<u32>,
    /// Nom choisi par l'utilisateur (vide : titre de la page).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub custom_title: String,
    /// Dernière fois que l'onglet a été regardé (date Unix).
    #[serde(default)]
    pub seen: u64,
    /// Position de lecture de la vidéo de l'onglet (secondes, en pause ?), pour la reprendre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<(f64, bool)>,
}

/// Conteneur : nom et couleur (le numéro donne son dossier de données).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Container {
    pub id: u32,
    pub name: String,
    pub color: String,
}

/// Groupe d'onglets (nom, couleur, replié ou non).
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
    /// Les autres fenêtres (la première est décrite par les champs ci-dessus).
    #[serde(default)]
    pub windows: Vec<SessionWindow>,
}

/// Une fenêtre enregistrée : ses onglets, l'onglet affiché et ses groupes.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct SessionWindow {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    #[serde(default)]
    pub groups: Vec<Group>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Download {
    pub id: u32,
    pub url: String,
    pub path: String,
    pub file: String,
    pub received: i64,
    pub total: i64,
    /// "progress", "paused", "done", "failed" ou "canceled"
    pub state: String,
    pub time: u64,
    /// Téléchargement accéléré (plusieurs connexions, reprise possible après redémarrage).
    #[serde(default)]
    pub accel: bool,
    /// Vitesse en octets par seconde et connexions ouvertes (pendant le téléchargement).
    #[serde(default)]
    pub speed: u64,
    #[serde(default)]
    pub connections: u32,
    /// Raison d'un échec.
    #[serde(default)]
    pub error: String,
    /// Téléchargé depuis un onglet privé : visible jusqu'à la fermeture, jamais écrit sur le disque.
    #[serde(default, skip_serializing)]
    pub private: bool,
    /// Téléchargé depuis un onglet « autre pays » (Tor) : ne doit jamais être relancé hors de Tor.
    #[serde(default, skip_serializing)]
    pub tor: bool,
    /// Vidéo téléchargée par yt-dlp (voir video.rs) : formats choisis ; vide pour un fichier ordinaire.
    /// Pendant le téléchargement, `path` est le dossier de destination.
    #[serde(default)]
    pub video: String,
    /// Vidéo : son seul (MP3).
    #[serde(default)]
    pub video_audio: bool,
    /// Vidéo : numéro dans la page si elle en contient plusieurs (0 sinon).
    #[serde(default)]
    pub video_item: u32,
    /// Vidéo : page qui a demandé le flux quand `url` est ce flux (vide : `url` est la page).
    #[serde(default)]
    pub video_referer: String,
    /// Morceaux téléchargés en parallèle (début, position, fin, en fraction du total) : barre segmentée.
    #[serde(default)]
    pub parts: Vec<[f32; 3]>,
}

pub struct Store {
    dir: PathBuf,
    /// Augmente à chaque changement des favoris (pour rafraîchir la barre de favoris).
    pub bookmarks_version: u64,
    pub settings: Settings,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<Visit>,
    pub downloads: Vec<Download>,
    next_download: u32,
    pub privacy: Privacy,
    privacy_dirty: bool,
    /// Historique modifié mais pas encore enregistré (voir `flush_history`).
    history_dirty: bool,
    /// Sites pour lesquels l'utilisateur a choisi de continuer en HTTP (jusqu'à la fermeture).
    pub http_ok: HashSet<String>,
    /// Extensions chargées par WebView2 : (identifiant, nom, activée).
    pub ext_loaded: Vec<(String, String, bool)>,
    /// Message d'installation d'une extension en cours ("" si rien).
    pub ext_status: String,
    /// Dernier relevé du gestionnaire des tâches.
    pub tasks: serde_json::Value,
    /// Favoris supprimés : (adresse, date), pour la synchronisation.
    pub removed_bookmarks: Vec<(String, u64)>,
    /// État de la synchronisation (affiché dans les paramètres).
    pub sync_status: String,
    /// Liste de lecture.
    pub reading: Vec<ReadingItem>,
    /// État de Tor (onglets « autre pays »).
    pub tor_status: serde_json::Value,
    /// Onglets à envoyer à l'autre PC à la prochaine synchronisation : (adresse, titre).
    pub outbox: Vec<(String, String)>,
    /// Onglets rangés automatiquement (rouvrables depuis la recherche d'onglets).
    pub archived: Vec<ArchivedTab>,
    /// Notes du panneau latéral.
    pub notes: Notes,
    /// Synchronisation étendue : pages retirées de l'historique et de la liste de lecture (adresse, date),
    /// et date du dernier « Effacer tout l'historique ».
    pub removed_visits: Vec<(String, u64)>,
    pub removed_reading: Vec<(String, u64)>,
    pub history_cleared: u64,
    /// Onglets ouverts dans toutes les fenêtres (pour les montrer sur les autres PC) : (adresse, titre).
    pub open_tabs: Vec<(String, String)>,
    /// Onglets reçus d'un autre PC, à ouvrir : (adresse, titre).
    pub inbox: Vec<(String, String)>,
    /// Onglets ouverts sur les autres PC : (nom du PC, onglets).
    pub remote_tabs: Vec<(String, Vec<(String, String)>)>,
}

/// Onglet rangé automatiquement.
#[derive(Serialize, Deserialize, Clone)]
pub struct ArchivedTab {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    pub time: u64,
    /// Conteneur de l'onglet : il se rouvre au même endroit, avec les mêmes connexions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<u32>,
}

/// Bloc-notes du panneau latéral (un seul texte, synchronisé avec les autres PC).
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Notes {
    pub text: String,
    pub time: u64,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load<T: for<'de> Deserialize<'de> + Default>(path: &Path) -> T {
    let Some(bytes) = read_data(path) else { return T::default() };
    match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => {
            keep_broken(path);
            T::default()
        }
    }
}

/// Lit un fichier de données (None s'il n'existe pas). Un fichier occupé un instant (antivirus,
/// sauvegarde…) est relu ; s'il reste illisible, il est mis de côté : le croire vide l'écraserait
/// à la prochaine sauvegarde.
pub fn read_data(path: &Path) -> Option<Vec<u8>> {
    for i in 0..10 {
        match std::fs::read(path) {
            Ok(b) => return Some(b),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(_) if i < 9 => std::thread::sleep(Duration::from_millis(100)),
            Err(_) => {}
        }
    }
    keep_broken(path);
    None
}

/// Un fichier de données illisible (abîmé, ou d'un format inconnu) est mis de côté
/// sous « nom.illisible-<date> » au lieu d'être écrasé à la prochaine sauvegarde.
pub fn keep_broken(path: &Path) {
    let empty = std::fs::metadata(path).map(|m| m.len() == 0).unwrap_or(true);
    if !empty {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let _ = std::fs::rename(path, path.with_file_name(format!("{name}.illisible-{}", now())));
    }
}

fn save<T: Serialize>(path: &Path, value: &T) {
    if let Ok(json) = serde_json::to_vec(value) {
        let _ = write_atomic(path, &json);
    }
}

/// Écriture faite par le fil d'arrière-plan : (fichier, contenu) ou « prévenir quand tout est écrit ».
enum Write {
    File(PathBuf, Vec<u8>),
    Flush(Sender<()>),
}

/// Fil qui écrit les gros fichiers souvent modifiés (historique, session) sans bloquer la fenêtre :
/// sur un disque lent ou avec l'antivirus qui analyse chaque fichier, une écriture peut prendre
/// longtemps. Les écritures sont faites dans l'ordre ; si plusieurs attendent pour le même
/// fichier, seule la dernière est faite.
fn writer() -> &'static Mutex<Sender<Write>> {
    static WRITER: OnceLock<Mutex<Sender<Write>>> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Write>();
        std::thread::spawn(move || write_loop(rx));
        Mutex::new(tx)
    })
}

fn write_loop(rx: Receiver<Write>) {
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        let mut waiting = Vec::new();
        for (i, job) in batch.iter().enumerate() {
            match job {
                Write::File(path, data) => {
                    let newer = batch[i + 1..].iter().any(|j| matches!(j, Write::File(p, _) if p == path));
                    if !newer {
                        let _ = write_atomic(path, data);
                    }
                }
                Write::Flush(done) => waiting.push(done.clone()),
            }
        }
        for done in waiting {
            let _ = done.send(());
        }
    }
}

/// Écriture atomique : fichier temporaire puis renommage. Le contenu est d'abord vraiment écrit sur le
/// disque : sinon une coupure de courant juste après peut laisser un fichier vide ou plein de zéros.
pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    std::io::Write::write_all(&mut f, data)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)
}

/// Enregistre `value` dans `path` en arrière-plan.
fn save_later<T: Serialize>(path: &Path, value: &T) {
    let Ok(json) = serde_json::to_vec(value) else { return };
    let job = Write::File(path.to_path_buf(), json);
    // Fil d'écriture indisponible : on écrit tout de suite.
    let unsent = match writer().lock() {
        Ok(tx) => tx.send(job).err().map(|e| e.0),
        Err(_) => Some(job),
    };
    if let Some(Write::File(path, json)) = unsent {
        let _ = write_atomic(&path, &json);
    }
}

/// Attend que les écritures en arrière-plan soient terminées (à la fermeture de Lynxi).
pub fn flush_writes() {
    let (tx, rx) = mpsc::channel();
    let sent = writer().lock().map(|w| w.send(Write::Flush(tx)).is_ok()).unwrap_or(false);
    if sent {
        let _ = rx.recv_timeout(Duration::from_secs(10));
    }
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let mut downloads: Vec<Download> = load(&dir.join("downloads.json"));
        // Un téléchargement interrompu par la fermeture du navigateur a échoué, sauf un
        // téléchargement accéléré : il reprendra là où il s'était arrêté.
        for d in &mut downloads {
            d.speed = 0;
            d.connections = 0;
            if d.state == "progress" || d.state == "paused" {
                let resumable = (d.accel && crate::accel::has_resume(&d.path)) || !d.video.is_empty();
                d.state = if resumable { "paused" } else { "failed" }.into();
            }
        }
        let next_download = downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        let mut settings: Settings = load(&dir.join("settings.json"));
        settings.adjust();
        // Aucun réglage enregistré (premier lancement, nouveau profil) : choix faits dans l'installateur.
        #[cfg(windows)]
        if !dir.join("settings.json").exists() {
            settings.apply_setup(crate::win::setup_choice(windows_core::w!("SearchSuggestions")), crate::win::setup_choice(windows_core::w!("SecureDns")));
        }
        // Moteur de recherche retiré (Wikipédia) ou inconnu : Google.
        if !crate::ENGINES.iter().any(|e| e.id == settings.engine) {
            settings.engine = "google".into();
        }
        let mut privacy: Privacy = load(&dir.join("privacy.json"));
        if privacy.since == 0 {
            privacy.since = now();
        }
        Store {
            privacy,
            privacy_dirty: false,
            history_dirty: false,
            http_ok: HashSet::new(),
            ext_loaded: Vec::new(),
            ext_status: String::new(),
            tasks: serde_json::Value::Null,
            removed_bookmarks: load(&dir.join("bookmarks-removed.json")),
            sync_status: String::new(),
            reading: load(&dir.join("reading.json")),
            tor_status: serde_json::Value::Null,
            outbox: load(&dir.join("outbox.json")),
            archived: load(&dir.join("archived.json")),
            notes: load(&dir.join("notes.json")),
            removed_visits: load(&dir.join("visits-removed.json")),
            removed_reading: load(&dir.join("reading-removed.json")),
            history_cleared: std::fs::read_to_string(dir.join("history-cleared")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0),
            open_tabs: Vec::new(),
            inbox: Vec::new(),
            remote_tabs: Vec::new(),
            settings,
            bookmarks: load(&dir.join("bookmarks.json")),
            history: load(&dir.join("history.json")),
            downloads,
            next_download,
            bookmarks_version: 1,
            dir,
        }
    }

    pub fn save_outbox(&self) {
        save(&self.dir.join("outbox.json"), &self.outbox);
    }

    pub fn save_notes(&self) {
        save_later(&self.dir.join("notes.json"), &self.notes);
    }

    /// Range un onglet (les 200 derniers sont gardés).
    pub fn archive_tab(&mut self, url: &str, title: &str, icon: &str, container: Option<u32>) {
        self.archived.retain(|a| a.url != url);
        let icon = if icon.len() < 4096 { icon.to_string() } else { String::new() };
        self.archived.insert(0, ArchivedTab { url: url.to_string(), title: title.to_string(), icon, time: now(), container });
        self.archived.truncate(200);
        save_later(&self.dir.join("archived.json"), &self.archived);
    }

    /// Retire un onglet rangé (rouvert ou supprimé) ; renvoie son adresse.
    pub fn unarchive(&mut self, index: usize) -> Option<ArchivedTab> {
        (index < self.archived.len()).then(|| {
            let a = self.archived.remove(index);
            save_later(&self.dir.join("archived.json"), &self.archived);
            a
        })
    }

    pub fn save_settings(&self) {
        save(&self.dir.join("settings.json"), &self.settings);
    }
    /// Retient le logo d'un site pour ses favoris (ceux de la même adresse ou, sans logo, du même site).
    /// Renvoie true si un favori a changé.
    pub fn set_bookmark_icon(&mut self, url: &str, icon: &str) -> bool {
        let host = crate::adblock::host_of(url);
        let mut changed = false;
        for b in &mut self.bookmarks {
            let same_url = b.url == url;
            let same_host = b.icon.is_empty() && crate::adblock::host_of(&b.url) == host;
            if (same_url || same_host) && b.icon != icon {
                b.icon = icon.to_string();
                changed = true;
            }
        }
        if changed {
            self.save_bookmarks();
        }
        changed
    }

    fn save_bookmarks(&mut self) {
        self.bookmarks_version += 1;
        save(&self.dir.join("bookmarks.json"), &self.bookmarks);
    }
    pub fn save_history(&mut self) {
        self.history_dirty = false;
        save_later(&self.dir.join("history.json"), &self.history);
    }
    /// Historique modifié et pas encore enregistré ?
    pub fn history_dirty(&self) -> bool {
        self.history_dirty
    }
    /// Enregistre l'historique s'il a changé depuis la dernière fois.
    pub fn flush_history(&mut self) {
        if self.history_dirty {
            self.save_history();
        }
    }
    pub fn save_downloads(&self) {
        let list: Vec<&Download> = self.downloads.iter().filter(|d| !d.private).collect();
        save_later(&self.dir.join("downloads.json"), &list);
    }

    pub fn load_session(&self) -> Session {
        load(&self.dir.join("session.json"))
    }
    pub fn save_session(&self, session: &Session) {
        save_later(&self.dir.join("session.json"), session);
    }

    /// Le bloqueur est-il actif pour ce site ?
    pub fn adblock_on(&self, host: &str) -> bool {
        self.settings.adblock && !self.settings.adblock_allow.iter().any(|h| h == host)
    }

    pub fn toggle_adblock_site(&mut self, host: &str) {
        let list = &mut self.settings.adblock_allow;
        if let Some(i) = list.iter().position(|h| h == host) {
            list.remove(i);
        } else {
            list.push(host.to_string());
        }
        self.save_settings();
    }

    /// Suggestions locales (favoris puis historique) pour la barre d'adresse.
    pub fn suggest(&self, query: &str, max: usize) -> Vec<(String, String, &'static str)> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let matches = |url: &str, title: &str| {
            let hay = format!("{} {}", url.to_lowercase(), title.to_lowercase());
            words.iter().all(|w| hay.contains(w.as_str()))
        };
        let mut out: Vec<(String, String, &'static str)> = Vec::new();
        for b in &self.bookmarks {
            if out.len() >= max {
                break;
            }
            if matches(&b.url, &b.title) {
                out.push((b.url.clone(), b.title.clone(), "bookmark"));
            }
        }
        // Historique : les pages les plus visitées d'abord, puis les plus récentes.
        let mut seen: std::collections::HashMap<&str, (usize, u64, &str)> = std::collections::HashMap::new();
        for v in &self.history {
            if matches(&v.url, &v.title) {
                let e = seen.entry(v.url.as_str()).or_insert((0, v.time, v.title.as_str()));
                e.0 += 1;
            }
        }
        let mut hist: Vec<_> = seen.into_iter().collect();
        hist.sort_by(|a, b| (b.1 .0, b.1 .1).cmp(&(a.1 .0, a.1 .1)));
        for (url, (_, _, title)) in hist {
            if out.len() >= max {
                break;
            }
            if !out.iter().any(|o| o.0 == url) {
                out.push((url.to_string(), title.to_string(), "history"));
            }
        }
        out
    }

    // ----- Favoris -----

    // ----- Liste de lecture -----

    pub fn in_reading(&self, url: &str) -> bool {
        self.reading.iter().any(|r| r.url == url)
    }
    /// Ajoute ou retire la page de la liste de lecture. Renvoie true si elle a été ajoutée.
    pub fn toggle_reading(&mut self, url: &str, title: &str, icon: &str) -> bool {
        let added = if self.in_reading(url) {
            self.reading.retain(|r| r.url != url);
            self.note_reading_removed(vec![url.to_string()]);
            false
        } else {
            let icon = if icon.len() < 2048 { icon.to_string() } else { String::new() };
            self.reading.insert(0, ReadingItem { url: url.into(), title: title.into(), icon, time: now(), read: false });
            true
        };
        self.save_reading();
        added
    }
    pub fn set_read(&mut self, url: &str, read: bool) {
        if let Some(r) = self.reading.iter_mut().find(|r| r.url == url) {
            r.read = read;
            self.save_reading();
        }
    }
    pub fn remove_reading(&mut self, url: &str) {
        self.reading.retain(|r| r.url != url);
        self.note_reading_removed(vec![url.to_string()]);
        self.save_reading();
    }
    pub fn clear_read(&mut self) {
        let gone: Vec<String> = self.reading.iter().filter(|r| r.read).map(|r| r.url.clone()).collect();
        self.reading.retain(|r| !r.read);
        self.note_reading_removed(gone);
        self.save_reading();
    }
    fn save_reading(&self) {
        save(&self.dir.join("reading.json"), &self.reading);
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    /// Ajoute ou retire un favori. Renvoie true s'il est maintenant en favori.
    pub fn toggle_bookmark(&mut self, url: &str, title: &str, icon: &str) -> bool {
        let added = if self.is_bookmarked(url) {
            self.bookmarks.retain(|b| b.url != url);
            self.bookmark_removed(url);
            false
        } else {
            let title = if title.trim().is_empty() { url } else { title };
            self.bookmarks.insert(0, Bookmark { url: url.into(), title: title.into(), time: now(), icon: icon.into() });
            true
        };
        self.save_bookmarks();
        added
    }

    /// Ajoute des favoris importés (sans doublons). Renvoie le nombre ajouté.
    pub fn import_bookmarks(&mut self, list: Vec<(String, String)>) -> usize {
        let mut added = 0;
        let now = now();
        for (url, title) in list {
            if !self.is_bookmarked(&url) {
                let title = if title.trim().is_empty() { url.clone() } else { title };
                self.bookmarks.push(Bookmark { url, title, time: now, icon: String::new() });
                added += 1;
            }
        }
        if added > 0 {
            self.save_bookmarks();
        }
        added
    }

    /// Ajoute des pages d'historique importées (une entrée par adresse). Renvoie le nombre ajouté.
    pub fn import_history(&mut self, list: Vec<(String, String, u64)>) -> usize {
        let known: std::collections::HashSet<String> = self.history.iter().map(|v| v.url.clone()).collect();
        let mut added = 0;
        for (url, title, time) in list {
            if !known.contains(&url) {
                self.history.push(Visit { url, title, time });
                added += 1;
            }
        }
        if added > 0 {
            self.history.sort_by(|a, b| b.time.cmp(&a.time));
            self.history.truncate(MAX_HISTORY);
            self.save_history();
        }
        added
    }

    pub fn remove_bookmark(&mut self, url: &str) {
        self.bookmarks.retain(|b| b.url != url);
        self.bookmark_removed(url);
        self.save_bookmarks();
    }

    /// Retient la suppression d'un favori (pour la synchronisation).
    fn bookmark_removed(&mut self, url: &str) {
        self.removed_bookmarks.retain(|r| r.0 != url);
        self.removed_bookmarks.push((url.to_string(), now()));
        save(&self.dir.join("bookmarks-removed.json"), &self.removed_bookmarks);
    }

    /// Remplace les favoris (après une synchronisation).
    pub fn replace_bookmarks(&mut self, list: Vec<Bookmark>, removed: Vec<(String, u64)>) {
        self.bookmarks = list;
        self.removed_bookmarks = removed;
        save(&self.dir.join("bookmarks-removed.json"), &self.removed_bookmarks);
        self.save_bookmarks();
    }

    // ----- Historique -----

    pub fn add_visit(&mut self, url: &str, title: &str) {
        if let Some(last) = self.history.first_mut() {
            if last.url == url {
                last.time = now();
                if !title.is_empty() {
                    last.title = title.into();
                }
                self.history_dirty = true;
                return;
            }
        }
        self.history.insert(0, Visit { url: url.into(), title: title.into(), time: now() });
        self.history.truncate(MAX_HISTORY);
        // Enregistré un peu plus tard (voir `flush_history`), pas à chaque page.
        self.history_dirty = true;
    }

    pub fn set_visit_title(&mut self, url: &str, title: &str) {
        if let Some(v) = self.history.iter_mut().take(20).find(|v| v.url == url) {
            if v.title != title {
                v.title = title.into();
                self.history_dirty = true;
            }
        }
    }

    pub fn delete_visit(&mut self, url: &str, time: u64) {
        self.history.retain(|v| !(v.url == url && v.time == time));
        self.removed_visits.push((url.to_string(), time));
        if self.removed_visits.len() > 2000 {
            self.removed_visits.drain(..self.removed_visits.len() - 2000);
        }
        save_later(&self.dir.join("visits-removed.json"), &self.removed_visits);
        self.save_history();
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save_history();
    }

    /// « Effacer tout l'historique » demandé par l'utilisateur : aussi sur les autres PC synchronisés.
    pub fn clear_history_everywhere(&mut self) {
        self.clear_history();
        self.history_cleared = now();
        self.removed_visits.clear();
        save_later(&self.dir.join("visits-removed.json"), &self.removed_visits);
        let _ = std::fs::write(self.dir.join("history-cleared"), self.history_cleared.to_string());
    }

    /// Remplace l'historique (après une synchronisation).
    pub fn replace_history(&mut self, history: Vec<Visit>, removed: Vec<(String, u64)>, cleared: u64) {
        self.history = history;
        self.history.truncate(MAX_HISTORY);
        self.history_dirty = true;
        if self.removed_visits != removed {
            self.removed_visits = removed;
            save_later(&self.dir.join("visits-removed.json"), &self.removed_visits);
        }
        if cleared > self.history_cleared {
            self.history_cleared = cleared;
            let _ = std::fs::write(self.dir.join("history-cleared"), cleared.to_string());
        }
    }

    /// Remplace la liste de lecture (après une synchronisation).
    pub fn replace_reading(&mut self, reading: Vec<ReadingItem>, removed: Vec<(String, u64)>) {
        self.reading = reading;
        self.save_reading();
        if self.removed_reading != removed {
            self.removed_reading = removed;
            save_later(&self.dir.join("reading-removed.json"), &self.removed_reading);
        }
    }

    fn note_reading_removed(&mut self, urls: Vec<String>) {
        let t = now();
        self.removed_reading.extend(urls.into_iter().map(|u| (u, t)));
        if self.removed_reading.len() > 1000 {
            self.removed_reading.drain(..self.removed_reading.len() - 1000);
        }
        save_later(&self.dir.join("reading-removed.json"), &self.removed_reading);
    }

    // ----- Vie privée -----

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn record_block(&mut self, host: &str) {
        self.privacy.blocked += 1;
        let key = crate::adblock::base_domain(host).to_string();
        *self.privacy.hosts.entry(key).or_insert(0) += 1;
        // On garde les 300 domaines les plus bloqués.
        if self.privacy.hosts.len() > 400 {
            let mut v: Vec<_> = self.privacy.hosts.drain().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            v.truncate(300);
            self.privacy.hosts = v.into_iter().collect();
        }
        self.privacy_dirty = true;
    }
    pub fn record_upgrade(&mut self) {
        self.privacy.upgrades += 1;
        self.privacy_dirty = true;
    }
    pub fn record_banner(&mut self) {
        self.privacy.banners += 1;
        self.privacy_dirty = true;
    }
    pub fn record_threat(&mut self) {
        self.privacy.threats += 1;
        self.privacy_dirty = true;
    }
    pub fn record_clean(&mut self) {
        self.privacy.cleaned += 1;
        self.privacy_dirty = true;
    }
    pub fn save_privacy(&mut self) {
        if self.privacy_dirty {
            self.privacy_dirty = false;
            save_later(&self.dir.join("privacy.json"), &self.privacy);
        }
    }
    pub fn reset_privacy(&mut self) {
        self.privacy = Privacy { since: now(), ..Default::default() };
        self.privacy_dirty = true;
        self.save_privacy();
    }

    /// Décision enregistrée pour cette autorisation (None = demander).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn perm(&self, origin: &str, kind: &str) -> Option<bool> {
        self.settings.site_perms.iter().find(|p| p.origin == origin && p.kind == kind).map(|p| p.allow)
    }
    pub fn set_perm(&mut self, origin: &str, kind: &str, allow: Option<bool>) {
        self.settings.site_perms.retain(|p| !(p.origin == origin && p.kind == kind));
        if let Some(allow) = allow {
            self.settings.site_perms.push(SitePerm { origin: origin.into(), kind: kind.into(), allow });
        }
        self.save_settings();
    }

    // ----- Téléchargements -----

    pub fn start_download(&mut self, url: String, path: String, total: i64, private: bool, tor: bool) -> u32 {
        let id = self.next_download;
        self.next_download += 1;
        let file = Path::new(&path)
            .file_name()
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_else(|| "fichier".into());
        self.downloads.insert(
            0,
            Download {
                id,
                url,
                path,
                file,
                received: 0,
                total,
                state: "progress".into(),
                time: now(),
                accel: false,
                speed: 0,
                connections: 0,
                error: String::new(),
                private: private || tor,
                tor,
                video: String::new(),
                video_audio: false,
                video_item: 0,
                video_referer: String::new(),
                parts: Vec::new(),
            },
        );
        self.downloads.truncate(MAX_DOWNLOADS);
        id
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn download_progress(&mut self, id: u32, received: i64, total: i64) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.received = received;
            if total > 0 {
                d.total = total;
            }
        }
    }

    /// Progression d'un téléchargement accéléré.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn accel_progress(&mut self, id: u32, received: u64, total: u64, speed: u64, connections: u32, parts: &[(u64, u64, u64)]) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            if d.state == "progress" {
                d.received = received as i64;
                d.total = total as i64;
                d.speed = speed;
                d.connections = connections;
                let t = total.max(1) as f64;
                let f = |v: u64| ((v as f64 / t).clamp(0.0, 1.0) * 10000.0).round() as f32 / 10000.0;
                d.parts = parts.iter().take(128).map(|&(a, p, e)| [f(a), f(p), f(e)]).collect();
            }
        }
    }

    /// Passe un téléchargement en pause (`true`) ou le relance (`false`).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_download_paused(&mut self, id: u32, paused: bool) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.state = if paused { "paused" } else { "progress" }.into();
            d.speed = 0;
            d.connections = 0;
            d.error.clear();
        }
        self.save_downloads();
    }

    /// Marque un téléchargement comme vidéo (yt-dlp) : formats choisis, son seul ?
    pub fn set_download_video(&mut self, id: u32, format: String, audio: bool, file: String, item: u32, referer: String) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.video = format;
            d.video_audio = audio;
            d.video_item = item;
            d.video_referer = referer;
            d.file = file;
        }
        self.save_downloads();
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_download_accel(&mut self, id: u32) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.accel = true;
        }
        self.save_downloads();
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_download_error(&mut self, id: u32, error: String) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.error = error;
        }
    }

    pub fn finish_download(&mut self, id: u32, state: &str, path: Option<String>) {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.state = state.into();
            d.parts.clear();
            d.speed = 0;
            d.connections = 0;
            if let Some(p) = path {
                if let Some(f) = Path::new(&p).file_name() {
                    d.file = f.to_string_lossy().into_owned();
                }
                d.path = p;
            }
            if state == "done" && d.total > 0 {
                d.received = d.total;
            }
        }
        self.save_downloads();
    }

    pub fn clear_finished_downloads(&mut self) {
        // Un téléchargement en pause reste dans la liste (son fichier en cours est gardé).
        self.downloads.retain(|d| d.state == "progress" || d.state == "paused");
        self.save_downloads();
    }

    pub fn download(&self, id: u32) -> Option<&Download> {
        self.downloads.iter().find(|d| d.id == id)
    }

    /// (nombre en cours, progression globale 0..1 ou -1 si inconnue)
    pub fn download_summary(&self) -> (usize, f64) {
        let active: Vec<_> = self.downloads.iter().filter(|d| d.state == "progress").collect();
        let total: i64 = active.iter().map(|d| d.total.max(0)).sum();
        let received: i64 = active.iter().map(|d| d.received).sum();
        let progress = if active.is_empty() {
            0.0
        } else if total > 0 && active.iter().all(|d| d.total > 0) {
            (received as f64 / total as f64).clamp(0.0, 1.0)
        } else {
            -1.0
        };
        (active.len(), progress)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn veille_plus_tot() {
        let read = |j: &str| {
            let mut s: Settings = serde_json::from_str(j).unwrap();
            s.adjust();
            s.sleep_minutes
        };
        assert_eq!(read("{}"), 5);
        assert_eq!(read(r#"{"sleep_minutes":10}"#), 5);
        assert_eq!(read(r#"{"sleep_minutes":0}"#), 0);
        assert_eq!(read(r#"{"sleep_minutes":30}"#), 30);
        assert_eq!(read(r#"{"sleep_minutes":10,"adjusted":1}"#), 10);
    }

    #[test]
    fn choix_de_l_installateur() {
        let mut s = Settings::default();
        s.apply_setup(None, None);
        assert!(s.suggest && s.doh == "quad9");
        s.apply_setup(Some(true), Some(true));
        assert!(s.suggest && s.doh == "quad9");
        s.apply_setup(Some(false), Some(false));
        assert!(!s.suggest && s.doh == "off");
    }

    #[test]
    fn fichiers_de_donnees() {
        let dir = std::env::temp_dir().join(format!("lynxi-data-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.json");
        assert!(read_data(&f).is_none());
        write_atomic(&f, b"[1]").unwrap();
        write_atomic(&f, b"[2]").unwrap();
        assert_eq!(read_data(&f).as_deref(), Some(&b"[2]"[..]));
        assert!(!dir.join("a.tmp").exists());
        // Fichier abîmé : mis de côté, jamais perdu.
        std::fs::write(&f, b"\0\0\0").unwrap();
        assert!(load::<Vec<u32>>(&f).is_empty());
        assert!(!f.exists());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fichier_illisible_garde_de_cote() {
        let dir = std::env::temp_dir().join(format!("lynxi-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bookmarks.json");
        std::fs::write(&path, b"{ pas du json").unwrap();
        let v: Vec<Bookmark> = load(&path);
        assert!(v.is_empty());
        assert!(!path.exists());
        let kept = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).any(|e| e.file_name().to_string_lossy().starts_with("bookmarks.json.illisible-"));
        assert!(kept);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ecritures_en_arriere_plan() {
        let dir = std::env::temp_dir().join(format!("lynxi-test-ecritures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.json");
        // Plusieurs enregistrements à la suite : le fichier contient le dernier une fois tout écrit.
        for n in 0..50u32 {
            save_later(&path, &n);
        }
        flush_writes();
        let last: u32 = load(&path);
        assert_eq!(last, 49);
        assert!(!path.with_extension("tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
