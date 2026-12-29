// Linux : ce que Lynxi demande directement à WebKitGTK (l'équivalent de win.rs).

use crate::rules::RuleList;
use crate::store::Store;
use crate::UserEvent;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;
use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, DeviceInfoPermissionRequest, Download, DownloadExt, GeolocationPermissionRequest, NavigationPolicyDecision, NavigationPolicyDecisionExt,
    LoadEvent, NavigationType, NotificationPermissionRequest, PermissionRequest, PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt, SnapshotOptions, SnapshotRegion,
    URIRequestExt, URIResponseExt, SettingsExt, UserMediaPermissionRequest, UserMediaPermissionRequestExt, WebContextExt, WebViewExt, WebsiteDataManagerExt, WindowPropertiesExt,
};
use webkit2gtk_sys as ffi;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

// ----- Bloqueur : règles compilées par WebKit (voir rules.rs) -----

/// Une liste compilée. Gardée jusqu'à la fin du programme ou au remplacement par une plus récente.
struct Filter(*mut ffi::WebKitUserContentFilter, bool);

impl Clone for Filter {
    fn clone(&self) -> Self {
        Filter(unsafe { ffi::webkit_user_content_filter_ref(self.0) }, self.1)
    }
}

impl Drop for Filter {
    fn drop(&mut self) {
        unsafe { ffi::webkit_user_content_filter_unref(self.0) }
    }
}

thread_local! {
    static FILTERS: RefCell<Vec<Filter>> = const { RefCell::new(Vec::new()) };
    /// Numéro des listes en service : il change à chaque mise à jour.
    static GENERATION: Cell<u32> = const { Cell::new(0) };
    /// Ce qui est déjà posé sur chaque vue : (numéro des listes, bloqueur de pubs actif).
    static APPLIED: RefCell<HashMap<String, (u32, bool)>> = RefCell::new(HashMap::new());
    static PERMS: RefCell<HashMap<u64, PermissionRequest>> = RefCell::new(HashMap::new());
    /// Téléchargements en cours, pour pouvoir les annuler.
    static DOWNLOADS: RefCell<HashMap<u32, Download>> = RefCell::new(HashMap::new());
    /// Programmes téléchargés en attente d'une réponse : (téléchargement, où l'enregistrer, question affichée).
    static RISKY: RefCell<HashMap<u64, (Held, bool)>> = RefCell::new(HashMap::new());
    /// Téléchargements retenus pendant qu'on vérifie si le serveur accepte plusieurs connexions.
    static PENDING: RefCell<HashMap<u32, Held>> = RefCell::new(HashMap::new());
    static POPUPS: RefCell<HashMap<usize, (gtk::Window, WebView)>> = RefCell::new(HashMap::new());
}

/// Chargement d'une série de listes, une par une.
struct Job {
    store: *mut ffi::WebKitUserContentFilterStore,
    todo: Vec<RuleList>,
    done: Vec<Filter>,
    proxy: EventLoopProxy<UserEvent>,
    /// Aucune liste en service (premier lancement) : chacune sert dès qu'elle est prête, sans attendre les autres.
    first: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe { gtk::glib::gobject_ffi::g_object_unref(self.store as *mut _) }
    }
}

/// Fait compiler les listes par WebKit (ou reprend ce qu'il a déjà compilé), puis envoie UserEvent::RulesReady.
pub fn load_rules(lists: Vec<RuleList>, dir: &std::path::Path, proxy: EventLoopProxy<UserEvent>) {
    let _ = std::fs::create_dir_all(dir);
    let Ok(path) = CString::new(dir.to_string_lossy().as_bytes()) else { return };
    let store = unsafe { ffi::webkit_user_content_filter_store_new(path.as_ptr()) };
    let first = FILTERS.with(|f| f.borrow().is_empty());
    crate::native::sweep_rules(dir, &lists);
    next_rule(Box::new(Job { store, todo: lists, done: Vec::new(), proxy, first }));
}

fn next_rule(job: Box<Job>) {
    if job.todo.is_empty() || (job.first && !job.done.is_empty()) {
        FILTERS.with(|f| *f.borrow_mut() = job.done.clone());
        GENERATION.with(|g| g.set(g.get() + 1));
        let _ = job.proxy.send_event(UserEvent::RulesReady);
    }
    let Some(id) = job.todo.first().and_then(|l| CString::new(l.id.as_str()).ok()) else { return };
    let store = job.store;
    unsafe { ffi::webkit_user_content_filter_store_load(store, id.as_ptr(), std::ptr::null_mut(), Some(rule_loaded), Box::into_raw(job) as *mut _) }
}

unsafe extern "C" fn rule_loaded(_: *mut gtk::glib::gobject_ffi::GObject, res: *mut gtk::gio::ffi::GAsyncResult, data: *mut std::ffi::c_void) {
    let mut job = Box::from_raw(data as *mut Job);
    let f = ffi::webkit_user_content_filter_store_load_finish(job.store, res, std::ptr::null_mut());
    if !f.is_null() {
        let list = job.todo.remove(0);
        job.done.push(Filter(f, list.ads));
        return next_rule(job);
    }
    // Pas encore compilée : WebKit le fait (quelques secondes pour les grandes listes, sans bloquer l'interface).
    let list = &job.todo[0];
    let file = gtk::gio::File::for_path(&list.path);
    let id = CString::new(list.id.as_str()).unwrap_or_default();
    let store = job.store;
    ffi::webkit_user_content_filter_store_save_from_file(store, id.as_ptr(), file.as_ptr(), std::ptr::null_mut(), Some(rule_saved), Box::into_raw(job) as *mut _);
}

unsafe extern "C" fn rule_saved(_: *mut gtk::glib::gobject_ffi::GObject, res: *mut gtk::gio::ffi::GAsyncResult, data: *mut std::ffi::c_void) {
    let mut job = Box::from_raw(data as *mut Job);
    let mut err = std::ptr::null_mut();
    let f = ffi::webkit_user_content_filter_store_save_from_file_finish(job.store, res, &mut err);
    let list = job.todo.remove(0);
    if f.is_null() {
        if !err.is_null() {
            let e: gtk::glib::Error = gtk::glib::translate::from_glib_full(err);
            eprintln!("règles refusées par WebKit ({}) : {e}", list.id);
        }
    } else {
        job.done.push(Filter(f, list.ads));
    }
    next_rule(job);
}

/// Pose les règles sur une page. `ads` : le bloqueur est actif sur ce site.
pub fn apply_rules(view: &WebView, ads: bool) {
    let now = (GENERATION.with(|g| g.get()), ads);
    let id = view.id().to_string();
    if APPLIED.with(|a| a.borrow_mut().insert(id, now)) == Some(now) {
        return;
    }
    apply_to(&view.webview(), ads);
}

fn apply_to(view: &webkit2gtk::WebView, ads: bool) {
    let Some(manager) = view.user_content_manager() else { return };
    let manager: *mut ffi::WebKitUserContentManager = manager.as_ptr();
    unsafe {
        ffi::webkit_user_content_manager_remove_all_filters(manager);
        FILTERS.with(|f| {
            for f in f.borrow().iter().filter(|f| ads || !f.1) {
                ffi::webkit_user_content_manager_add_filter(manager, f.0);
            }
        });
    }
}

/// Une vue va disparaître : son nom pourra resservir pour une autre, qui devra recevoir les règles.
pub fn forget(view: &WebView) {
    let id = view.id().to_string();
    APPLIED.with(|a| a.borrow_mut().remove(&id));
}

// ----- Réglages de chaque page -----

/// Protections et demandes d'une page qui vient d'être créée.
pub fn setup(view: &WebView, tab: u32, private: bool, tor: bool, proxy: EventLoopProxy<UserEvent>, store: Arc<Mutex<Store>>) {
    let wv = view.webview();
    let (block_cookies, tracking) = {
        let s = store.lock().unwrap();
        (s.settings.block_third_party_cookies, s.settings.tracking != "off")
    };
    if let Some(data) = wv.website_data_manager() {
        data.set_itp_enabled(tracking);
        if let Some(c) = data.cookie_manager() {
            c.set_accept_policy(if block_cookies { CookieAcceptPolicy::NoThirdParty } else { CookieAcceptPolicy::Always });
        }
    }
    let ads = store.lock().unwrap().settings.adblock;
    apply_rules(view, ads);
    permissions(&wv, tab, private, tor, proxy.clone(), store.clone());
    let p = proxy.clone();
    wv.connect_is_playing_audio_notify(move |w| {
        let _ = p.send_event(UserEvent::Audio(tab, w.is_playing_audio()));
    });
    // Une page sans fond est blanche dans tous les navigateurs : avec la couleur du thème sombre, son texte noir
    // serait illisible. Seulement quand la nouvelle page arrive, pour ne pas faire de flash blanc avant.
    let st = store.clone();
    wv.connect_load_changed(move |w, ev| {
        if ev == LoadEvent::Committed {
            let web = w.uri().is_some_and(|u| crate::pages::internal_page(&u).is_none());
            let (r, g, b) = if web { (255, 255, 255) } else { crate::theme::background(&st.lock().unwrap().settings) };
            let c = |v: u8| v as f64 / 255.0;
            w.set_background_color(&gtk::gdk::RGBA::new(c(r), c(g), c(b), 1.0));
        }
    });
    keep_unknown_files(&wv);
    downloads(&wv, private, tor, proxy.clone(), store.clone());
    let p = proxy.clone();
    wv.connect_web_process_terminated(move |_, why| {
        if why != webkit2gtk::WebProcessTerminationReason::TerminatedByApi {
            let _ = p.send_event(UserEvent::PageCrashed(tab));
        }
    });
    popups(&wv, tab, private, proxy, store);
}

/// Caméra, micro, position, notifications… : Lynxi demande et retient le choix par site, comme sous Windows.
fn permissions(wv: &webkit2gtk::WebView, tab: u32, private: bool, tor: bool, proxy: EventLoopProxy<UserEvent>, store: Arc<Mutex<Store>>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    wv.connect_permission_request(move |w, req| {
        let kind = if let Some(m) = req.downcast_ref::<UserMediaPermissionRequest>() {
            if m.is_for_video_device() { "camera" } else if m.is_for_audio_device() { "microphone" } else { "other" }
        } else if req.is::<GeolocationPermissionRequest>() {
            "geolocation"
        } else if req.is::<NotificationPermissionRequest>() {
            "notifications"
        } else if req.is::<DeviceInfoPermissionRequest>() {
            // Noms des caméras et des micros : refusés sans rien demander (ils servent à reconnaître un PC).
            req.deny();
            return true;
        } else {
            return false; // autres : WebKit refuse
        };
        let Some(origin) = w.uri().and_then(|u| crate::passwords::origin_of(&u)) else {
            req.deny();
            return true;
        };
        if tor && kind == "geolocation" {
            req.deny();
            return true;
        }
        let saved = store.lock().unwrap().perm(&origin, kind).filter(|allow| !private || !allow);
        match saved {
            Some(true) => req.allow(),
            Some(false) => req.deny(),
            None => {
                let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                PERMS.with(|p| p.borrow_mut().insert(id, req.clone()));
                let _ = proxy.send_event(UserEvent::Permission(tab, id, origin, kind.to_string()));
            }
        }
        true
    });
}

pub fn answer_permission(id: u64, allow: bool) {
    if let Some(req) = PERMS.with(|p| p.borrow_mut().remove(&id)) {
        if allow { req.allow() } else { req.deny() }
    }
}

// ----- Petites fenêtres (« Se connecter avec Google »…) -----

/// Une page ouvre une fenêtre. Un lien : nouvel onglet. window.open : on ne sait qu'après si la page voulait une petite
/// fenêtre ou un onglet, WebKit le dit juste avant de l'afficher.
fn popups(wv: &webkit2gtk::WebView, tab: u32, private: bool, proxy: EventLoopProxy<UserEvent>, store: Arc<Mutex<Store>>) {
    wv.connect_create(move |opener, action| {
        let url = action.clone().request().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
        let hidden = !opener.is_mapped();
        if hidden || POPUPS.with(|p| p.borrow().len()) >= 6 {
            return None;
        }
        let host = crate::adblock::host_of(&url);
        let safe = url.is_empty() || url == "about:blank" || url.starts_with("https://") || (url.starts_with("http://") && crate::is_local_host(&url));
        let link = action.clone().navigation_type() == NavigationType::LinkClicked;
        if link || !safe || crate::adblock::is_blocked(&host) || crate::threats::blocked_url(&url) {
            let _ = proxy.send_event(UserEvent::NewTab(tab, url));
            return None;
        }
        popup(opener, url, tab, private, proxy.clone(), store.clone())
    });
}

/// Taille de départ d'une petite fenêtre : aucune page ne demande celle-là, elle sert à savoir si une taille a été demandée.
const POPUP_SIZE: (i32, i32) = (503, 653);

fn popup(opener: &webkit2gtk::WebView, url: String, tab: u32, private: bool, proxy: EventLoopProxy<UserEvent>, store: Arc<Mutex<Store>>) -> Option<gtk::Widget> {
    let from = opener.uri().map(|u| crate::adblock::host_of(&u)).unwrap_or_default();
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    let boxed = gtk::Box::new(gtk::Orientation::Vertical, 0);
    window.add(&boxed);
    window.set_default_size(POPUP_SIZE.0, POPUP_SIZE.1);
    if let Some(top) = opener.toplevel().and_then(|t| t.downcast::<gtk::Window>().ok()) {
        window.set_transient_for(Some(&top));
        window.set_position(gtk::WindowPosition::CenterOnParent);
    }
    let protect = crate::protect_js(&store.lock().unwrap().settings);
    // wry répond à la navigation pour la vue principale ; ici les contrôles sont faits plus bas (connect_decide_policy).
    let view = WebViewBuilder::new()
        .with_related_view(opener.clone())
        .with_incognito(private)
        .with_visible(true)
        .with_initialization_script_for_main_only(protect, false)
        .build_gtk(&boxed)
        .map_err(|e| eprintln!("petite fenêtre impossible : {e}"))
        .ok()?;
    let wv = view.webview();
    let key = window.as_ptr() as usize;
    let ads = store.lock().unwrap().adblock_on(&from);
    apply_to(&wv, ads);
    permissions(&wv, tab, private, false, proxy.clone(), store.clone());
    keep_unknown_files(&wv);

    // Son titre montre toujours le site affiché : une fausse page de connexion ne peut pas se cacher.
    let title = move |w: &webkit2gtk::WebView| {
        let u = w.uri().map(|u| u.to_string()).unwrap_or_default();
        let host = if u.starts_with("http") { crate::adblock::host_of(&u) } else { from.clone() };
        if host.is_empty() { "Lynxi".to_string() } else { format!("{} - Lynxi", crate::host_end(&host, 48)) }
    };
    window.set_title(&title(&wv));
    let win = window.downgrade();
    wv.connect_uri_notify(move |w| {
        if let Some(win) = win.upgrade() {
            win.set_title(&title(w));
        }
    });

    // Sites dangereux, et http:// quand Lynxi n'accepte que https:// : refusés, l'onglet normal sait quoi répondre.
    let (win, p, st) = (window.downgrade(), proxy.clone(), store);
    wv.connect_decide_policy(move |w, decision, kind| {
        if kind != PolicyDecisionType::NavigationAction {
            return false;
        }
        let url = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|d| d.navigation_action())
            .and_then(|a| a.request())
            .and_then(|r| r.uri())
            .map(|u| u.to_string())
            .unwrap_or_default();
        let insecure = url.starts_with("http://") && !crate::is_local_host(&url) && {
            let s = st.lock().unwrap();
            s.settings.https_only && !s.http_ok.contains(&crate::adblock::host_of(&url))
        };
        if !insecure && !crate::threats::blocked_url(&url) && !crate::pages::own_address(&url) {
            return false;
        }
        decision.ignore();
        if insecure && !crate::threats::blocked_url(&url) {
            w.load_uri(&format!("https://{}", &url["http://".len()..]));
            return true;
        }
        let _ = p.send_event(UserEvent::NewTab(tab, url));
        if let Some(win) = win.upgrade() {
            win.close();
        }
        true
    });

    let win = window.downgrade();
    let p = proxy.clone();
    wv.connect_ready_to_show(move |w| {
        let Some(win) = win.upgrade() else { return };
        // Rien demandé par la page : WebKit donne la taille de départ de la fenêtre.
        let size = w.window_properties().map(|p| p.geometry()).filter(|g| g.width() > 0 && g.height() > 0 && (g.width(), g.height()) != POPUP_SIZE);
        if let Some(g) = size {
            // La page choisit la taille, jamais l'endroit : elle pourrait cacher la fenêtre.
            win.resize(g.width().clamp(360, 2000), g.height().clamp(200, 1400));
            win.show_all();
            win.present();
        } else {
            // Rien de demandé : c'était un onglet.
            if url.starts_with("http") {
                let _ = p.send_event(UserEvent::NewTab(tab, url.clone()));
                win.close();
            } else {
                win.show_all();
            }
        }
    });
    let win = window.downgrade();
    wv.connect_close(move |_| {
        if let Some(win) = win.upgrade() {
            win.close();
        }
    });
    window.connect_destroy(move |_| {
        // Plus tard : la vue ne doit pas disparaître pendant qu'elle envoie elle-même ce signal.
        gtk::glib::idle_add_local_once(move || {
            POPUPS.with(|p| p.borrow_mut().remove(&key));
        });
    });
    let widget = wv.upcast::<gtk::Widget>();
    POPUPS.with(|p| p.borrow_mut().insert(key, (window, view)));
    Some(widget)
}

pub fn close_popups() {
    let all: Vec<gtk::Window> = POPUPS.with(|p| p.borrow().values().map(|v| v.0.clone()).collect());
    for w in all {
        w.close();
    }
}

// ----- Téléchargements -----

/// Téléchargement retenu : son fichier n'est créé qu'une fois la réponse connue.
#[derive(Clone)]
struct Held {
    download: Download,
    id: u32,
    path: String,
    /// Adresse, taille et nombre de connexions, si Lynxi peut le reprendre avec son moteur accéléré.
    accel: Option<(String, u64, usize)>,
    /// Vrai quand Lynxi s'en occupe lui-même : la fin annoncée par WebKit ne compte plus.
    taken: std::rc::Rc<Cell<bool>>,
    proxy: EventLoopProxy<UserEvent>,
}

/// Tous les téléchargements des pages de ce contexte passent par Lynxi. wry installe les siens pour chaque vue
/// (y compris la barre d'onglets) et le premier installé gagnerait : le fichier irait n'importe où, sans apparaître
/// dans la liste. Ils sont donc retirés, et ceux des vues suivantes passent après.
fn downloads(wv: &webkit2gtk::WebView, private: bool, tor: bool, proxy: EventLoopProxy<UserEvent>, store: Arc<Mutex<Store>>) {
    use gtk::glib::translate::IntoGlib;
    use std::ptr::null_mut;
    let Some(ctx) = wv.context() else { return };
    unsafe {
        let signal = gtk::glib::subclass::SignalId::lookup("download-started", ctx.type_());
        let Some(signal) = signal else { return };
        // Un par un : avant GLib 2.78 (Ubuntu 22.04, Debian 12), g_signal_handlers_disconnect_matched ne fait rien
        // quand on ne lui donne que le nom du signal.
        let obj = ctx.as_ptr() as *mut gtk::glib::gobject_ffi::GObject;
        loop {
            let id = gtk::glib::gobject_ffi::g_signal_handler_find(obj, gtk::glib::gobject_ffi::G_SIGNAL_MATCH_ID, signal.into_glib(), 0, null_mut(), null_mut(), null_mut());
            if id == 0 {
                break;
            }
            gtk::glib::gobject_ffi::g_signal_handler_disconnect(obj, id);
        }
    }
    ctx.connect_download_started(move |_, d| {
        let (proxy, store) = (proxy.clone(), store.clone());
        let entry: std::rc::Rc<Cell<Option<u32>>> = Default::default();
        let taken: std::rc::Rc<Cell<bool>> = Default::default();
        let failed: std::rc::Rc<Cell<Option<String>>> = Default::default();

        let (e, t, st, px) = (entry.clone(), taken.clone(), store.clone(), proxy.clone());
        d.connect_decide_destination(move |d, name| {
            let url = d.request().and_then(|r| r.uri()).map(|u| u.to_string()).unwrap_or_default();
            // data: sans nom : WebKit proposerait les données elles-mêmes.
            let name = if url.starts_with("data:") && url.contains(name) { "fichier" } else { name };
            let dir = crate::video::downloads_dir();
            let _ = std::fs::create_dir_all(&dir);
            let path = crate::native::free_path(&dir, name).display().to_string();
            let total = d.response().map(|r| r.content_length()).unwrap_or(0);
            let id = st.lock().unwrap().start_download(url.clone(), path.clone(), total as i64, private, tor);
            e.set(Some(id));
            let _ = px.send_event(UserEvent::Downloads);
            // Site connu pour distribuer des virus : rien n'est écrit sur le disque.
            if crate::threats::blocked_url(&url) {
                t.set(true);
                d.cancel();
                fail(&st, id, crate::threats::BAD_SITE);
                return true;
            }
            DOWNLOADS.with(|x| x.borrow_mut().insert(id, d.clone()));
            // Onglet ouvert seulement pour ce fichier : il resterait vide.
            if let Some(v) = d.web_view().filter(|v| !v.can_go_back() && v.uri().is_none_or(|u| u.is_empty() || u == "about:blank" || u == url)) {
                gtk::glib::idle_add_local_once(move || v.load_uri(&crate::internal_url("newtab")));
            }
            // Gros fichier depuis un onglet normal : plusieurs connexions (jamais en privé ni par Tor).
            let (on, connections) = {
                let s = st.lock().unwrap();
                (s.settings.dl_accel, s.settings.dl_connections.clamp(2, 16) as usize)
            };
            let accel = on && !private && !tor && url.starts_with("http") && total >= crate::accel::MIN_SIZE;
            let held = Held {
                download: d.clone(),
                id,
                path: path.clone(),
                accel: accel.then(|| (url.clone(), total, connections)),
                taken: t.clone(),
                proxy: px.clone(),
            };
            // Programme : on demande avant de le garder. WebKit attend la destination.
            if crate::risky_file(&path) {
                static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
                let rid = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                RISKY.with(|r| r.borrow_mut().insert(rid, (held, false)));
                let file = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let _ = px.send_event(UserEvent::RiskyDownload(0, rid, file, crate::adblock::host_of(&url)));
            } else {
                go(held);
            }
            true
        });

        // Progression : au plus 5 mises à jour par seconde.
        let (e, t, st, px) = (entry.clone(), taken.clone(), store.clone(), proxy.clone());
        let last = Cell::new(std::time::Instant::now());
        d.connect_received_data(move |d, _| {
            let Some(id) = e.get().filter(|_| !t.get()) else { return };
            if last.get().elapsed().as_millis() >= 200 {
                last.set(std::time::Instant::now());
                let total = d.response().map(|r| r.content_length()).unwrap_or(0);
                st.lock().unwrap().download_progress(id, d.received_data_length() as i64, total as i64);
                let _ = px.send_event(UserEvent::Downloads);
            }
        });

        let f = failed.clone();
        d.connect_failed(move |_, err| {
            let canceled = err.matches(webkit2gtk::DownloadError::CancelledByUser);
            f.set(Some(if canceled { String::new() } else { err.message().to_string() }));
        });

        // « finished » arrive toujours, même après un échec.
        let (st, px) = (store, proxy);
        d.connect_finished(move |d| {
            let Some(id) = entry.get() else { return };
            DOWNLOADS.with(|x| x.borrow_mut().remove(&id));
            if taken.get() {
                return;
            }
            RISKY.with(|r| r.borrow_mut().retain(|_, h| h.0.id != id));
            let path = d.destination().map(|p| p.to_string());
            match failed.take() {
                Some(why) if why.is_empty() => st.lock().unwrap().finish_download(id, "canceled", None),
                Some(why) => fail(&st, id, &why),
                None => match path.as_deref().map_or(Ok(()), |p| crate::threats::check_file(p, "", "")) {
                    Err(why) => fail(&st, id, &why),
                    _ => {
                        let size = d.received_data_length() as i64;
                        let mut s = st.lock().unwrap();
                        s.download_progress(id, size, size);
                        s.finish_download(id, "done", path);
                    }
                },
            }
            let _ = px.send_event(UserEvent::Downloads);
        });
    });
}

/// Un fichier que WebKit ne sait pas afficher (.zip, .deb…) est téléchargé ; sans ça, la page reste vide.
fn keep_unknown_files(wv: &webkit2gtk::WebView) {
    wv.connect_decide_policy(|_, decision, kind| {
        let Some(r) = decision.downcast_ref::<ResponsePolicyDecision>().filter(|_| kind == PolicyDecisionType::Response) else { return false };
        // Seulement la page elle-même : une image ou un cadre ne doit pas lancer de téléchargement tout seul.
        if r.is_mime_type_supported() || !r.is_main_frame_main_resource() {
            return false;
        }
        decision.download();
        true
    });
}

/// Téléchargement raté, avec la raison affichée dans la liste.
fn fail(store: &Arc<Mutex<Store>>, id: u32, why: &str) {
    let mut s = store.lock().unwrap();
    let lang = crate::i18n::resolve(&s.settings.language);
    s.set_download_error(id, crate::errors::friendly(&lang, why));
    s.finish_download(id, "failed", None);
}

/// Laisse partir un téléchargement : par WebKit, ou d'abord la vérification pour plusieurs connexions.
fn go(held: Held) {
    let view = held.download.web_view();
    let (Some((url, total, connections)), Some(view)) = (held.accel.clone(), view) else {
        held.download.set_destination(&held.path);
        return;
    };
    let (id, path, proxy) = (held.id, held.path.clone(), held.proxy.clone());
    PENDING.with(|p| p.borrow_mut().insert(id, held));
    // Page d'origine : jamais une page interne de Lynxi (elle ne doit pas être révélée aux sites).
    let page = view.uri().map(|u| u.to_string()).filter(|u| crate::pages::internal_page(u).is_none()).unwrap_or_default();
    let ua = WebViewExt::settings(&view).and_then(|s| s.user_agent()).map(|u| u.to_string()).unwrap_or_default();
    // Cookies « SameSite=Strict » : seulement si le téléchargement part d'une page du même site, comme le ferait WebKit.
    let same_origin = crate::accel::same_origin(&page, &url);
    let secure = url.starts_with("https://");
    let target = url.clone();
    let probe = move |cookies: String| {
        std::thread::spawn(move || {
            let req = crate::accel::probe(&url, &cookies, &page, &ua, total).ok().map(|p| crate::accel::Request {
                id,
                path,
                referrer: crate::accel::referer_for(&page, &p.url),
                user_agent: ua,
                cookies: if p.same_host { cookies } else { String::new() },
                connections,
                probe: p,
                max_chunk: 0,
            });
            let _ = proxy.send_event(UserEvent::AccelProbe(id, req));
        });
    };
    let Some(manager) = view.website_data_manager().and_then(|m| m.cookie_manager()) else {
        return probe(String::new());
    };
    manager.cookies(&target, gtk::gio::Cancellable::NONE, move |list| {
        let mut parts = Vec::new();
        for mut c in list.unwrap_or_default() {
            let strict = c.same_site_policy() == soup::SameSitePolicy::Strict;
            if (strict && !same_origin) || (c.is_secure() && !secure) {
                continue;
            }
            let (name, value) = (c.name().unwrap_or_default(), c.value().unwrap_or_default());
            // Un nom ou une valeur avec retour à la ligne ou « ; » casserait l'en-tête Cookie.
            if name.is_empty() || format!("{name}{value}").contains(['\r', '\n', ';']) {
                continue;
            }
            parts.push(format!("{name}={value}"));
        }
        probe(parts.join("; "));
    });
}

/// Réponse de la vérification : Lynxi reprend le téléchargement avec plusieurs connexions, ou le laisse à WebKit.
pub fn accel_decide(id: u32, req: Option<crate::accel::Request>, store: Arc<Mutex<Store>>, proxy: EventLoopProxy<UserEvent>) {
    let Some(held) = PENDING.with(|p| p.borrow_mut().remove(&id)) else { return };
    let Some(req) = req else { return held.download.set_destination(&held.path) };
    held.taken.set(true);
    held.download.cancel();
    if crate::threats::blocked_url(&req.probe.url) {
        fail(&store, id, crate::threats::BAD_SITE);
        let _ = proxy.send_event(UserEvent::Downloads);
        return;
    }
    store.lock().unwrap().set_download_accel(id);
    crate::accel::start(req, None, crate::accel_notify(store, proxy));
}

pub fn answer_risky(rid: u64, keep: bool) {
    if let Some((held, _)) = RISKY.with(|r| r.borrow_mut().remove(&rid)) {
        if keep { go(held) } else { held.download.cancel() }
    }
}

/// La question vient d'être affichée pour ce téléchargement.
pub fn risky_shown(rid: u64) {
    RISKY.with(|r| {
        if let Some(h) = r.borrow_mut().get_mut(&rid) {
            h.1 = true;
        }
    });
}

/// Le bandeau a été fermé ou remplacé sans réponse : les programmes en attente sont annulés.
pub fn cancel_shown_risky() {
    let ids: Vec<u64> = RISKY.with(|r| r.borrow().iter().filter(|(_, h)| h.1).map(|(id, _)| *id).collect());
    for id in ids {
        answer_risky(id, false);
    }
}

/// Annule un téléchargement fait par WebKit. Faux s'il n'est plus en cours.
pub fn cancel_download(id: u32) -> bool {
    PENDING.with(|p| p.borrow_mut().remove(&id));
    let d = DOWNLOADS.with(|x| x.borrow().get(&id).cloned());
    if let Some(d) = &d {
        d.cancel();
    }
    d.is_some()
}

// ----- Outils -----

pub fn set_muted(view: &WebView, muted: bool) {
    view.webview().set_is_muted(muted);
}

pub fn screenshot(view: &WebView, full: bool, proxy: EventLoopProxy<UserEvent>) {
    let region = if full { SnapshotRegion::FullDocument } else { SnapshotRegion::Visible };
    view.webview().snapshot(region, SnapshotOptions::NONE, gtk::gio::Cancellable::NONE, move |res| {
        let run = || -> Result<String, String> {
            let png = encode(res.map_err(|e| e.to_string())?, None, "png")?;
            crate::native::save_picture(&png)
        };
        let _ = proxy.send_event(UserEvent::Screenshot(run()));
    });
}

/// Miniature de l'onglet, pour l'aperçu au survol.
pub fn thumbnail(view: &WebView, tab: u32, proxy: EventLoopProxy<UserEvent>) {
    view.webview().snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, gtk::gio::Cancellable::NONE, move |res| {
        use base64::Engine;
        if let Some(jpg) = res.ok().and_then(|s| encode(s, Some(280), "jpeg").ok()) {
            let _ = proxy.send_event(UserEvent::Thumb(tab, format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpg))));
        }
    });
}

fn encode(surface: gtk::cairo::Surface, width: Option<i32>, format: &str) -> Result<Vec<u8>, String> {
    let image = gtk::cairo::ImageSurface::try_from(surface).map_err(|_| "pas d'image".to_string())?;
    let pix = gtk::gdk::pixbuf_get_from_surface(&image, 0, 0, image.width(), image.height()).ok_or("pas d'image")?;
    let pix = match width.filter(|w| *w < pix.width()) {
        Some(w) => pix.scale_simple(w, (pix.height() * w / pix.width()).max(1), gtk::gdk_pixbuf::InterpType::Bilinear).ok_or("pas d'image")?,
        None => pix,
    };
    pix.save_to_bufferv(format, &[]).map_err(|e| e.to_string())
}

/// Le bureau est-il en mode sombre ? GNOME et les bureaux récents ne le disent qu'ici, pas dans les réglages de GTK 3.
pub fn system_dark() -> bool {
    let pref = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).output();
    if let Ok(o) = pref {
        let v = String::from_utf8_lossy(&o.stdout).to_string();
        if v.contains("prefer-") {
            return v.contains("dark");
        }
    }
    gtk::Settings::default().and_then(|s| s.gtk_theme_name()).is_some_and(|n| n.to_lowercase().contains("dark"))
}

const DESKTOP: &str = "lynxi.desktop";

/// Lynxi ouvre-t-il les liens de l'ordinateur ? Rien s'il n'est pas installé (paquet .deb), le bureau ne le connaît pas alors.
pub fn is_default_browser() -> Option<bool> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    let dirs = ["/usr/share/applications".into(), "/usr/local/share/applications".into(), home.join(".local/share/applications")];
    if !dirs.iter().any(|d| d.join(DESKTOP).exists()) {
        return None;
    }
    let out = std::process::Command::new("xdg-settings").args(["check", "default-web-browser", DESKTOP]).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim() == "yes")
}

pub fn set_default_browser() {
    let _ = std::process::Command::new("xdg-settings").args(["set", "default-web-browser", DESKTOP]).status();
}

/// « Enregistrer la page » : la page complète dans un seul fichier (MHTML), à l'endroit choisi.
pub fn save_page(view: &WebView) -> bool {
    let wv = view.webview();
    let parent = wv.toplevel().and_then(|t| t.downcast::<gtk::Window>().ok());
    let dialog = gtk::FileChooserNative::new(None, parent.as_ref(), gtk::FileChooserAction::Save, None, None);
    let title = wv.title().map(|t| t.to_string()).unwrap_or_default();
    let name = crate::video::file_name(&title, false);
    dialog.set_current_name(&format!("{}.mhtml", name.trim_end_matches(".mp4")));
    dialog.set_current_folder(crate::video::downloads_dir());
    dialog.set_do_overwrite_confirmation(true);
    if dialog.run() == gtk::ResponseType::Accept {
        if let Some(file) = dialog.file() {
            wv.save_to_file(&file, webkit2gtk::SaveMode::Mhtml, gtk::gio::Cancellable::NONE, |r| {
                if let Err(e) = r {
                    eprintln!("page non enregistrée : {e}");
                }
            });
        }
    }
    true
}
