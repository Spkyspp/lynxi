// Bloqueur par listes de filtres (EasyList, EasyPrivacy, uBlock Origin…), avec adblock-rust,
// le moteur du bloqueur de Brave. Il complète la liste de domaines d'adblock.rs : les règles
// visent des adresses précises (« /ads/banner.js ») et masquent les emplacements de pub vides
// dans les pages (filtres esthétiques « ## »).
//
// Les listes sont téléchargées depuis GitHub (dépôts officiels de chaque liste), gardées dans
// le profil et mises à jour une fois par jour en arrière-plan. Le moteur compilé est enregistré
// pour démarrer en quelques millisecondes.

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime};

/// Listes proposées : (identifiant, nom, adresse ; vide pour « regional »).
pub const LISTS: &[(&str, &str, &str)] = &[
    ("easylist", "EasyList (publicités)", "https://raw.githubusercontent.com/easylist/easylist/gh-pages/easylist.txt"),
    ("easyprivacy", "EasyPrivacy (traqueurs)", "https://raw.githubusercontent.com/easylist/easylist/gh-pages/easyprivacy.txt"),
    ("ublock", "uBlock Origin : filtres", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/filters.txt"),
    ("ublock-privacy", "uBlock Origin : vie privée", "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt"),
    ("annoyances", "Fanboy Annoyances (fenêtres surgissantes, widgets)", "https://raw.githubusercontent.com/easylist/easylist/gh-pages/fanboy-annoyance.txt"),
    ("regional", "Liste de ta langue", ""),
];

/// Liste propre à la langue de l'interface (pubs des sites de ce pays).
fn regional(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "fr" => "https://raw.githubusercontent.com/easylist/listefr/master/liste_fr.txt",
        "zh" => "https://raw.githubusercontent.com/easylist/easylistchina/master/easylistchina.txt",
        "de" => "https://raw.githubusercontent.com/AdguardTeam/FiltersRegistry/master/filters/filter_6_German/filter.txt",
        "ru" => "https://raw.githubusercontent.com/AdguardTeam/FiltersRegistry/master/filters/filter_1_Russian/filter.txt",
        "ja" => "https://raw.githubusercontent.com/AdguardTeam/FiltersRegistry/master/filters/filter_7_Japanese/filter.txt",
        "es" | "pt" => "https://raw.githubusercontent.com/AdguardTeam/FiltersRegistry/master/filters/filter_9_Spanish/filter.txt",
        _ => return None,
    })
}

/// Nom affiché de la liste régionale ("" si aucune pour cette langue).
pub fn regional_name(lang: &str) -> &'static str {
    match lang {
        "fr" => "Liste FR",
        "zh" => "EasyList China",
        "de" => "AdGuard German",
        "ru" => "AdGuard Russian",
        "ja" => "AdGuard Japanese",
        "es" | "pt" => "AdGuard Spanish/Portuguese",
        _ => "",
    }
}

/// Une liste se met à jour au plus une fois par jour.
const MAX_AGE: Duration = Duration::from_secs(24 * 3600);

struct State {
    engine: Option<Arc<Engine>>,
    /// Ce qui a servi à construire le moteur (listes, filtres perso) : on le reconstruit si ça change.
    key: String,
    /// Nombre de règles chargées (affiché dans les Paramètres) et date de la dernière mise à jour.
    rules: usize,
    updated: u64,
    status: String,
}

fn state() -> &'static RwLock<State> {
    static S: OnceLock<RwLock<State>> = OnceLock::new();
    S.get_or_init(|| RwLock::new(State { engine: None, key: String::new(), rules: 0, updated: 0, status: String::new() }))
}

/// Une seule construction à la fois (démarrage, changement de réglage, mise à jour quotidienne).
fn build_lock() -> &'static Mutex<()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
}

pub fn dir() -> PathBuf {
    crate::data_dir().join("filters")
}

/// Listes à charger : (identifiant, adresse).
fn wanted(enabled: &[String], lang: &str) -> Vec<(String, String)> {
    LISTS
        .iter()
        .filter(|(id, ..)| enabled.iter().any(|e| e == id))
        .filter_map(|(id, _, url)| {
            if *id == "regional" {
                regional(lang).map(|u| (format!("regional-{lang}"), u.to_string()))
            } else {
                Some((id.to_string(), url.to_string()))
            }
        })
        .collect()
}

/// Texte de chaque liste activée, déjà téléchargée, et filtres personnels à la fin (Mac et Linux : voir rules.rs).
#[cfg(not(windows))]
pub fn texts(enabled: &[String], user: &str, lang: &str) -> Vec<String> {
    let mut out: Vec<String> = wanted(enabled, lang).iter().filter_map(|(id, _)| std::fs::read_to_string(dir().join(format!("{id}.txt"))).ok()).collect();
    out.push(user.to_string());
    out
}

fn age(path: &Path) -> Option<Duration> {
    let m = std::fs::metadata(path).ok()?.modified().ok()?;
    SystemTime::now().duration_since(m).ok()
}

fn hash(s: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(s.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// Télécharge une liste (5 Mo au plus). Le fichier n'est remplacé que si le téléchargement a réussi.
fn download(url: &str, path: &Path) -> Result<(), String> {
    let mut resp = crate::update::agent(60).get(url).call().map_err(|e| e.to_string())?;
    let text = resp.body_mut().with_config().limit(16 << 20).read_to_string().map_err(|e| e.to_string())?;
    // Une vraie liste contient au moins quelques règles (pas une page d'erreur).
    if text.lines().filter(|l| !l.starts_with('!') && !l.trim().is_empty()).count() < 50 {
        return Err("liste vide".into());
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Construit (ou recharge) le moteur. `force` : télécharger même si les listes ont moins d'un jour.
/// Appelé dans un fil d'arrière-plan : peut prendre quelques secondes la première fois.
pub fn refresh(enabled: Vec<String>, user: String, lang: String, force: bool) {
    let _guard = build_lock().lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir();
    let _ = std::fs::create_dir_all(&dir);
    let lists = wanted(&enabled, &lang);
    // 1. Mise à jour des listes trop anciennes (ou absentes).
    let mut errors = Vec::new();
    for (id, url) in &lists {
        let path = dir.join(format!("{id}.txt"));
        let stale = age(&path).map(|a| a > MAX_AGE).unwrap_or(true);
        if stale || force {
            set_status("download");
            if let Err(e) = download(url, &path) {
                errors.push(format!("{id}: {e}"));
            }
        }
    }
    // 2. Clé du moteur : listes (et leur date), filtres perso, version du moteur.
    let mut key = format!("v1;{}", hash(&user));
    for (id, _) in &lists {
        let p = dir.join(format!("{id}.txt"));
        let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
        let secs = m.and_then(|m| m.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        key.push_str(&format!(";{id}:{secs}"));
    }
    if state().read().map(|s| s.key == key && s.engine.is_some()).unwrap_or(false) {
        finish_status(&errors);
        return;
    }
    // 3. Moteur déjà compilé avec cette clé : chargement immédiat.
    let cache = dir.join("engine.dat");
    if let Ok(bytes) = std::fs::read(&cache) {
        if let Some(rest) = bytes.strip_prefix(format!("{key}\n").as_bytes()) {
            let mut e = Engine::default();
            if e.deserialize(rest).is_ok() {
                let rules = std::fs::read_to_string(dir.join("engine.count")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
                install(e, key, rules);
                finish_status(&errors);
                return;
            }
        }
    }
    // 4. Sinon : compilation des listes.
    set_status("build");
    let mut fs = FilterSet::new(false);
    let mut rules = 0;
    for (id, _) in &lists {
        if let Ok(text) = std::fs::read_to_string(dir.join(format!("{id}.txt"))) {
            rules += text.lines().filter(|l| !l.starts_with('!') && !l.starts_with('[') && !l.trim().is_empty()).count();
            fs.add_filter_list(text, ParseOptions::default());
        }
    }
    if !user.trim().is_empty() {
        fs.add_filter_list(user.clone(), ParseOptions::default());
        rules += user.lines().filter(|l| !l.trim().is_empty()).count();
    }
    let engine = Engine::new_with_filter_set(fs);
    let mut data = format!("{key}\n").into_bytes();
    data.extend(engine.serialize());
    let _ = std::fs::write(dir.join("engine.tmp"), &data).and_then(|_| std::fs::rename(dir.join("engine.tmp"), &cache));
    let _ = std::fs::write(dir.join("engine.count"), rules.to_string());
    install(engine, key, rules);
    finish_status(&errors);
}

fn install(engine: Engine, key: String, rules: usize) {
    if let Ok(mut s) = state().write() {
        s.engine = Some(Arc::new(engine));
        s.key = key;
        s.rules = rules;
        s.updated = crate::store::now();
    }
}

fn set_status(s: &str) {
    if let Ok(mut st) = state().write() {
        st.status = s.into();
    }
}

fn finish_status(errors: &[String]) {
    set_status(&if errors.is_empty() { String::new() } else { format!("error:{}", errors.join(", ")) });
}

/// Vide le moteur (bloqueur par listes désactivé : aucune liste choisie).
pub fn clear() {
    if let Ok(mut s) = state().write() {
        s.engine = None;
        s.key.clear();
        s.rules = 0;
    }
}

/// État pour la page des Paramètres : (règles, date de mise à jour, état).
pub fn info() -> (usize, u64, String) {
    state().read().map(|s| (if s.engine.is_some() { s.rules } else { 0 }, s.updated, s.status.clone())).unwrap_or_default()
}

fn engine() -> Option<Arc<Engine>> {
    state().read().ok()?.engine.clone()
}

/// Décision des listes pour une requête : Some(true) bloquer, Some(false) exception
/// explicite (« @@ », à laisser passer), None aucune règle.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn check(url: &str, source: &str, kind: &str) -> Option<bool> {
    let e = engine()?;
    let kind = match kind {
        "fetch" => "xmlhttprequest",
        k => k,
    };
    let req = Request::new(url, source, kind, "get").ok()?;
    let r = e.check_network_request(&req);
    if r.should_block() {
        Some(true)
    } else if r.exception.is_some() {
        Some(false)
    } else {
        None
    }
}

/// Règles « ## » à appliquer à une page : sélecteurs CSS à cacher, venant des filtres propres
/// au site et des filtres génériques qui correspondent aux classes et identifiants donnés.
/// `known` : sélecteurs déjà envoyés à cette page (pour n'envoyer que les nouveaux).
pub fn cosmetic(url: &str, classes: &[String], ids: &[String], first: bool) -> Vec<String> {
    let Some(e) = engine() else { return Vec::new() };
    let r = e.url_cosmetic_resources(url);
    let mut out: Vec<String> = if first { r.hide_selectors.into_iter().collect() } else { Vec::new() };
    if !r.generichide && (!classes.is_empty() || !ids.is_empty()) {
        let exceptions: HashSet<String> = r.exceptions;
        out.extend(e.hidden_class_id_selectors(classes.iter().map(|s| s.as_str()), ids.iter().map(|s| s.as_str()), &exceptions));
    }
    out
}

/// Feuille de style qui cache ces sélecteurs (les sélecteurs invalides sont ignorés un par un par le script).
pub fn css(selectors: &[String]) -> String {
    selectors
        .iter()
        .filter(|s| !s.contains('{') && !s.contains('}') && s.len() < 1000)
        .map(|s| format!("{s}{{display:none!important}}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Règle « Masquer cet élément » : « site##sélecteur ».
pub fn hide_rule(host: &str, selector: &str) -> Option<String> {
    let host = host.trim().trim_start_matches("www.");
    let sel = selector.trim();
    let ok_host = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    let ok_sel = !sel.is_empty() && sel.len() < 500 && !sel.contains('\n') && !sel.contains('{') && !sel.contains('}');
    (ok_host && ok_sel).then(|| format!("{host}##{sel}"))
}

/// Script injecté dans chaque page (cadre principal) : demande les règles esthétiques et
/// les applique. Les classes et identifiants nouveaux sont envoyés au plus toutes les secondes.
pub const COSMETIC_JS: &str = r##"(() => {
  if (window.top !== window || window.__lxCos || !location.protocol.startsWith("http")) return;
  const seen = new Set(), queue = { c: new Set(), i: new Set() };
  let style = null, timer = 0, sent = 0;
  const send = (first) => {
    timer = 0;
    if (sent > 60) return;
    sent++;
    const c = [...queue.c].slice(0, 2000), i = [...queue.i].slice(0, 2000);
    queue.c.clear(); queue.i.clear();
    window.ipc.postMessage("cos:" + JSON.stringify({ u: location.href, c, i, f: !!first }));
  };
  const scan = (root) => {
    const els = root.querySelectorAll ? root.querySelectorAll("[class],[id]") : [];
    const add = (el) => {
      if (el.id && !seen.has("#" + el.id)) { seen.add("#" + el.id); queue.i.add(el.id); }
      if (el.classList) for (const c of el.classList) if (!seen.has("." + c)) { seen.add("." + c); queue.c.add(c); }
    };
    if (root.nodeType === 1) add(root);
    for (const el of els) add(el);
    if ((queue.c.size || queue.i.size) && !timer) timer = setTimeout(send, 1000);
  };
  Object.defineProperty(window, "__lxCos", { value: (css) => {
    if (!style) { style = document.createElement("style"); style.id = "lx-cos"; (document.head || document.documentElement).appendChild(style); }
    for (const rule of css.split("\n")) { try { style.sheet.insertRule(rule, style.sheet.cssRules.length); } catch (e) {} }
  }});
  send(true);
  const start = () => {
    scan(document.documentElement);
    new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1) scan(n); })
      .observe(document.documentElement, { childList: true, subtree: true });
  };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", start); else start();
})();"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regles_masquer() {
        assert_eq!(hide_rule("www.ex.com", "div.pub > a").as_deref(), Some("ex.com##div.pub > a"));
        assert_eq!(hide_rule("ex.com", "a{}"), None);
        assert_eq!(hide_rule("ex com", "a"), None);
        assert_eq!(css(&["div.pub".into(), "x{y}".into()]), "div.pub{display:none!important}");
    }

    #[test]
    fn listes_voulues() {
        let on: Vec<String> = vec!["easylist".into(), "regional".into()];
        let w = wanted(&on, "fr");
        assert_eq!(w.len(), 2);
        assert_eq!(w[1].0, "regional-fr");
        // Pas de liste régionale pour cette langue : seulement EasyList.
        assert_eq!(wanted(&on, "hi").len(), 1);
    }

    #[test]
    fn moteur() {
        let mut fs = FilterSet::new(false);
        fs.add_filter_list("||ads.example.com^\n@@||ads.example.com/ok.js\nexample.org##.banner\n##.adsbox".into(), ParseOptions::default());
        install(Engine::new_with_filter_set(fs), "test".into(), 3);
        assert_eq!(check("https://ads.example.com/x.js", "https://site.com/", "script"), Some(true));
        assert_eq!(check("https://ads.example.com/ok.js", "https://site.com/", "script"), Some(false));
        assert_eq!(check("https://cdn.site.com/app.js", "https://site.com/", "script"), None);
        let sel = cosmetic("https://example.org/", &["adsbox".into(), "x".into()], &[], true);
        assert!(sel.contains(&".banner".to_string()) && sel.contains(&".adsbox".to_string()), "{sel:?}");
    }
}
