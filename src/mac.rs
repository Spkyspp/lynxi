// Mac : ce que Lynxi demande directement à WebKit et à macOS (l'équivalent de win.rs).

use crate::rules::RuleList;
use crate::UserEvent;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::MainThreadMarker;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtMacOS};

/// Listes compilées en service : (liste, bloqueur de pubs).
type Filters = Vec<(Retained<WKContentRuleList>, bool)>;

thread_local! {
    static FILTERS: RefCell<Filters> = const { RefCell::new(Vec::new()) };
    /// Numéro des listes en service : il change à chaque mise à jour.
    static GENERATION: Cell<u32> = const { Cell::new(0) };
    /// Ce qui est déjà posé sur chaque vue : (numéro des listes, bloqueur de pubs actif).
    static APPLIED: RefCell<HashMap<String, (u32, bool)>> = RefCell::new(HashMap::new());
    static MENU: RefCell<Option<muda::Menu>> = const { RefCell::new(None) };
}

struct Job {
    store: Retained<WKContentRuleListStore>,
    todo: Vec<RuleList>,
    done: Filters,
    proxy: EventLoopProxy<UserEvent>,
    /// Aucune liste en service (premier lancement) : chacune sert dès qu'elle est prête, sans attendre les autres.
    first: bool,
}

/// Fait compiler les listes par WebKit (ou reprend ce qu'il a déjà compilé), puis envoie UserEvent::RulesReady.
pub fn load_rules(lists: Vec<RuleList>, dir: &std::path::Path, proxy: EventLoopProxy<UserEvent>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let _ = std::fs::create_dir_all(dir);
    let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
    let Some(store) = (unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }) else { return };
    let first = FILTERS.with(|f| f.borrow().is_empty());
    crate::native::sweep_rules(dir, &lists);
    next_rule(Job { store, todo: lists, done: Vec::new(), proxy, first });
}

fn next_rule(job: Job) {
    if job.todo.is_empty() || (job.first && !job.done.is_empty()) {
        FILTERS.with(|f| *f.borrow_mut() = job.done.clone());
        GENERATION.with(|g| g.set(g.get() + 1));
        let _ = job.proxy.send_event(UserEvent::RulesReady);
    }
    if job.todo.is_empty() {
        return;
    }
    let (store, id) = (job.store.clone(), NSString::from_str(&job.todo[0].id));
    // Un bloc peut en théorie être rappelé : le travail n'est pris qu'une fois.
    let job = Cell::new(Some(job));
    let found = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
        let Some(mut job) = job.take() else { return };
        match unsafe { Retained::retain(list) } {
            Some(l) => {
                let ads = job.todo.remove(0).ads;
                job.done.push((l, ads));
                next_rule(job);
            }
            None => compile(job),
        }
    });
    unsafe { store.lookUpContentRuleListForIdentifier_completionHandler(Some(&id), Some(&found)) };
}

/// Pas encore compilée : WebKit le fait (quelques secondes pour les grandes listes, sans bloquer l'interface).
fn compile(mut job: Job) {
    let list = job.todo.remove(0);
    let Ok(text) = std::fs::read_to_string(&list.path) else { return next_rule(job) };
    let (store, id, text) = (job.store.clone(), NSString::from_str(&list.id), NSString::from_str(&text));
    let job = Cell::new(Some(job));
    let done = RcBlock::new(move |l: *mut WKContentRuleList, err: *mut NSError| {
        let Some(mut job) = job.take() else { return };
        match unsafe { Retained::retain(l) } {
            Some(l) => job.done.push((l, list.ads)),
            None => {
                let e = unsafe { err.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_default();
                eprintln!("règles refusées par WebKit ({}) : {e}", list.id);
            }
        }
        next_rule(job);
    });
    unsafe { store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&id), Some(&text), Some(&done)) };
}

/// Pose les règles sur une page. `ads` : le bloqueur est actif sur ce site.
pub fn apply_rules(view: &WebView, ads: bool) {
    let now = (GENERATION.with(|g| g.get()), ads);
    let id = view.id().to_string();
    if APPLIED.with(|a| a.borrow_mut().insert(id, now)) == Some(now) {
        return;
    }
    let manager = view.manager();
    unsafe {
        manager.removeAllContentRuleLists();
        FILTERS.with(|f| {
            for (list, _) in f.borrow().iter().filter(|f| ads || !f.1) {
                manager.addContentRuleList(list);
            }
        });
    }
}

/// Une page sans fond est blanche dans tous les navigateurs : avec la couleur du thème sombre, son texte noir serait
/// illisible. Les pages de Lynxi gardent la couleur du thème.
pub fn set_page_background(view: &WebView, white: bool) {
    use objc2_foundation::{ns_string, NSNumber, NSObjectNSKeyValueCoding};
    unsafe { view.webview().setValue_forKey(Some(&NSNumber::numberWithBool(white)), ns_string!("drawsBackground")) };
}

/// Une vue va disparaître : son nom pourra resservir pour une autre, qui devra recevoir les règles.
pub fn forget(view: &WebView) {
    let id = view.id().to_string();
    APPLIED.with(|a| a.borrow_mut().remove(&id));
}

// ----- Données des sites -----

/// Numéro du rangement de WebKit pour les données (cookies…) du profil ouvert, ou d'un de ses conteneurs.
/// Rien pour le profil principal : il utilise le rangement normal.
pub fn store_id(container: Option<u32>) -> Option<[u8; 16]> {
    use sha2::{Digest, Sha256};
    let profile = crate::profiles::current();
    if container.is_none() && profile == crate::profiles::DEFAULT {
        return None;
    }
    let hash = Sha256::digest(format!("lynxi:{profile}:{}", container.map(|c| c.to_string()).unwrap_or_default()));
    hash[..16].try_into().ok()
}

/// « Effacer les données à la fermeture » : fait au démarrage suivant, avant d'ouvrir le premier site.
pub fn wipe(toolbar: &WebView, containers: impl Iterator<Item = u32>) {
    let _ = toolbar.clear_all_browsing_data();
    for id in containers.filter_map(|c| store_id(Some(c))) {
        <WebView as wry::WebViewExtDarwin>::remove_data_store(&id, |_| {});
    }
}

// ----- Outils -----

type Picture = RcBlock<dyn Fn(*mut objc2_app_kit::NSImage, *mut NSError)>;

/// Image de la partie visible de la page, en PNG ou en JPEG.
fn snapshot(view: &WebView, width: Option<f64>, jpeg: bool, done: impl Fn(Result<Vec<u8>, String>) + 'static) {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    use objc2_foundation::{NSDictionary, NSNumber};
    let Some(mtm) = MainThreadMarker::new() else { return };
    let conf = unsafe { objc2_web_kit::WKSnapshotConfiguration::new(mtm) };
    if let Some(w) = width {
        unsafe { conf.setSnapshotWidth(Some(&NSNumber::numberWithDouble(w))) };
    }
    let block: Picture = RcBlock::new(move |img: *mut objc2_app_kit::NSImage, err: *mut NSError| {
        let run = || -> Result<Vec<u8>, String> {
            let img = unsafe { img.as_ref() }.ok_or_else(|| error_text(err))?;
            let tiff = img.TIFFRepresentation().ok_or("pas d'image")?;
            let rep = NSBitmapImageRep::imageRepWithData(&tiff).ok_or("pas d'image")?;
            let kind = if jpeg { NSBitmapImageFileType::JPEG } else { NSBitmapImageFileType::PNG };
            let data = unsafe { rep.representationUsingType_properties(kind, &NSDictionary::new()) }.ok_or("pas d'image")?;
            Ok(data.to_vec())
        };
        done(run());
    });
    unsafe { view.webview().takeSnapshotWithConfiguration_completionHandler(Some(&conf), &block) };
}

fn error_text(err: *mut NSError) -> String {
    unsafe { err.as_ref() }.map(|e| e.localizedDescription().to_string()).unwrap_or_else(|| "erreur inconnue".into())
}

pub fn screenshot(view: &WebView, proxy: EventLoopProxy<UserEvent>) {
    snapshot(view, None, false, move |r| {
        let _ = proxy.send_event(UserEvent::Screenshot(r.and_then(|png| crate::native::save_picture(&png))));
    });
}

/// Miniature de l'onglet, pour l'aperçu au survol.
pub fn thumbnail(view: &WebView, tab: u32, proxy: EventLoopProxy<UserEvent>) {
    snapshot(view, Some(280.0), true, move |r| {
        use base64::Engine;
        if let Ok(jpg) = r {
            let _ = proxy.send_event(UserEvent::Thumb(tab, format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg))));
        }
    });
}

/// « Enregistrer la page » : la page complète dans un seul fichier (.webarchive, lu par Safari), dans Téléchargements.
pub fn save_page(view: &WebView, title: &str) -> bool {
    let name = crate::video::file_name(title, false);
    let dir = crate::video::downloads_dir();
    let path = crate::native::free_path(&dir, &format!("{}.webarchive", name.trim_end_matches(".mp4")));
    let block = RcBlock::new(move |data: *mut objc2_foundation::NSData, err: *mut NSError| match unsafe { data.as_ref() } {
        Some(d) => match std::fs::write(&path, d.to_vec()) {
            Ok(()) => crate::open_path(&path.display().to_string(), true),
            Err(e) => eprintln!("page non enregistrée : {e}"),
        },
        None => eprintln!("page non enregistrée : {}", error_text(err)),
    });
    unsafe { view.webview().createWebArchiveDataWithCompletionHandler(&block) };
    true
}

/// Lynxi ouvre-t-il les liens du Mac ? Rien si ce n'est pas la vraie application (lancée hors de son .app).
pub fn is_default_browser() -> Option<bool> {
    let app = app_url()?;
    let link = NSURL::URLWithString(&NSString::from_str("https://example.com"))?;
    let now = objc2_app_kit::NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&link)?;
    Some(now.path().map(|p| p.to_string()) == app.path().map(|p| p.to_string()))
}

fn app_url() -> Option<Retained<NSURL>> {
    let url = objc2_foundation::NSBundle::mainBundle().bundleURL();
    url.path().is_some_and(|p| p.to_string().ends_with(".app")).then_some(url)
}

/// macOS demande lui-même la confirmation.
pub fn set_default_browser() {
    let Some(app) = app_url() else { return };
    let space = objc2_app_kit::NSWorkspace::sharedWorkspace();
    for scheme in ["http", "https"] {
        space.setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(&app, &NSString::from_str(scheme), None);
    }
}

/// WebKit n'a pas de réglage public pour couper le son d'une page : on le fait dans la page.
pub fn set_muted(view: &WebView, muted: bool) {
    let _ = view.evaluate_script(&format!(
        r#"(() => {{
  window.__lxMute = {muted};
  for (const m of document.querySelectorAll("video, audio")) m.muted = {muted};
  if (!window.__lxMuteOn) {{
    window.__lxMuteOn = 1;
    document.addEventListener("play", (e) => {{ if (window.__lxMute) e.target.muted = true; }}, true);
  }}
}})();"#
    ));
}

// ----- Menu de l'application (en haut de l'écran) -----

/// Sans menu Édition, Cmd+C et Cmd+V ne marchent dans aucune page : c'est lui qui les porte sur Mac.
/// Quitter passe par Lynxi (et non par macOS), pour que la session soit enregistrée.
pub fn set_menu(quit: &str, edit: &str, window: &str, proxy: EventLoopProxy<UserEvent>) {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem as P, Submenu};
    let quit = MenuItem::with_id("quit", quit, true, Some(Accelerator::new(Modifiers::META, Code::KeyQ)));
    let build = || -> muda::Result<Menu> {
        let app = Submenu::with_items("Lynxi", true, &[&P::hide(None), &P::hide_others(None), &P::show_all(None), &P::separator(), &quit])?;
        let edit = Submenu::with_items(edit, true, &[&P::undo(None), &P::redo(None), &P::separator(), &P::cut(None), &P::copy(None), &P::paste(None), &P::select_all(None)])?;
        let window = Submenu::with_items(window, true, &[&P::minimize(None), &P::fullscreen(None)])?;
        Menu::with_items(&[&app, &edit, &window])
    };
    let Ok(menu) = build() else { return };
    menu.init_for_nsapp();
    MENU.with(|m| *m.borrow_mut() = Some(menu));
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if e.id.0 == "quit" {
            let _ = proxy.send_event(UserEvent::Quit);
        }
    })));
}
