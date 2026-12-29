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
