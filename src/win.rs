// Fonctions propres à Windows (WebView2) :
// - téléchargements avec progression réelle (octets reçus / taille totale) et annulation
// - plein écran des vidéos (bouton plein écran de YouTube, etc.)
// - zoom et raccourcis gérés par Lynxi plutôt que par WebView2

use crate::store::Store;
use crate::UserEvent;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows_core::{w, Interface, BOOL, PWSTR};
use wry::WebViewExtWindows;

thread_local! {
    /// Image que le moteur donne à la place d'un logo absent (voir send_icon).
    static GLOBE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// Lien trouvé par la page au dernier clic droit : (onglet, adresse).
    static CONTEXT_LINK: RefCell<Option<(u32, String)>> = const { RefCell::new(None) };
    /// Téléchargements en cours, pour pouvoir les annuler.
    static OPERATIONS: RefCell<HashMap<u32, ICoreWebView2DownloadOperation>> = RefCell::new(HashMap::new());
    /// Autorisations en attente de la réponse de l'utilisateur.
    static PERMS: RefCell<HashMap<u64, (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral)>> = RefCell::new(HashMap::new());
    /// Programmes téléchargés en attente de confirmation (id → (arguments, report, montré à l'utilisateur ?)).
    static RISKY: RefCell<HashMap<u64, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral, bool, Option<AccelCtx>)>> = RefCell::new(HashMap::new());
    /// Téléchargements retenus le temps de vérifier s'ils peuvent être accélérés
    /// (id → (arguments, report, « repris par Lynxi »)).
    static PENDING: RefCell<HashMap<u32, (ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Deferral, Rc<Cell<bool>>)>> = RefCell::new(HashMap::new());
}

/// Ce qu'il faut pour reprendre un téléchargement de WebView2 avec le moteur accéléré.
#[derive(Clone)]
struct AccelCtx {
    id: u32,
    url: String,
    path: String,
    total: u64,
    connections: usize,
    sender: ICoreWebView2,
    taken: Rc<Cell<bool>>,
    proxy: EventLoopProxy<UserEvent>,
}

/// Réponse de l'utilisateur pour un programme téléchargé : le garder ou l'annuler.
pub fn answer_risky(id: u64, keep: bool) {
    if let Some((args, deferral, _, accel)) = RISKY.with(|r| r.borrow_mut().remove(&id)) {
        unsafe {
            if !keep {
                let _ = args.SetCancel(true);
                let _ = deferral.Complete();
                return;
            }
            match accel {
                Some(ctx) => begin_accel(args, deferral, ctx),
                None => {
                    let _ = deferral.Complete();
                }
            }
        }
    }
}

/// Le téléchargement est retenu : on lit les cookies du site (ceux de cet onglet, donc de son
/// conteneur) et on vérifie en arrière-plan que le serveur accepte plusieurs connexions.
/// La réponse revient par `UserEvent::AccelProbe`, puis `accel_decide`.
unsafe fn begin_accel(args: ICoreWebView2DownloadStartingEventArgs, deferral: ICoreWebView2Deferral, ctx: AccelCtx) {
    PENDING.with(|p| p.borrow_mut().insert(ctx.id, (args, deferral, ctx.taken.clone())));
    // Page d'origine : jamais une page interne de Lynxi (elle ne doit pas être révélée aux sites).
    let page = pwstr(|p| ctx.sender.Source(p));
    let page = if crate::pages::internal_page(&page).is_some() { String::new() } else { page };
    // Cookies « SameSite=Strict » : seulement si le téléchargement part d'une page du même site,
    // comme le ferait le navigateur (sinon un site pourrait déclencher une requête « authentifiée »).
    let same_origin_page = crate::accel::same_origin(&page, &ctx.url);
    let secure_url = ctx.url.starts_with("https://");
    let ua = ctx
        .sender
        .Settings()
        .ok()
        .and_then(|s| s.cast::<ICoreWebView2Settings2>().ok())
        .map(|s| pwstr(|p| s.UserAgent(p)))
        .unwrap_or_default();
    let manager = ctx.sender.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager());
    let uri = windows_core::HSTRING::from(ctx.url.as_str());
    let probe = move |cookies: String| {
        let AccelCtx { id, url, path, total, connections, proxy, .. } = ctx.clone();
        let (page, ua) = (page.clone(), ua.clone());
        std::thread::spawn(move || {
            let req = crate::accel::probe(&url, &cookies, &page, &ua, total).ok().map(|p| crate::accel::Request {
                id,
                path,
                // Seulement ce que le navigateur enverrait à l'adresse finale (jamais l'adresse
                // complète de la page à un autre site) : c'est aussi ce qui est écrit sur le disque.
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
    let Ok(manager) = manager else {
        probe(String::new());
        return;
    };
    let probe2 = probe.clone();
    let res = manager.GetCookies(
        &uri,
        &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
            let mut parts = Vec::new();
            if let Some(list) = list {
                let mut n = 0u32;
                list.Count(&mut n)?;
                for i in 0..n {
                    let c = list.GetValueAtIndex(i)?;
                    let (name, value) = (pwstr(|p| c.Name(p)), pwstr(|p| c.Value(p)));
                    let mut same_site = COREWEBVIEW2_COOKIE_SAME_SITE_KIND::default();
                    let strict = c.SameSite(&mut same_site).is_err() || same_site == COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT;
                    let mut secure = BOOL::default();
                    let secure = c.IsSecure(&mut secure).is_err() || secure.as_bool();
                    if (strict && !same_origin_page) || (secure && !secure_url) {
                        continue;
                    }
                    // Un nom ou une valeur avec retour à la ligne ou « ; » casserait l'en-tête Cookie.
                    if name.is_empty() || format!("{name}{value}").contains(['\r', '\n', ';']) {
                        continue;
                    }
                    parts.push(format!("{name}={value}"));
                }
            }
            probe2(parts.join("; "));
            Ok(())
        })),
    );
    if res.is_err() {
        probe(String::new());
    }
}

/// Réponse de la vérification : Lynxi reprend le téléchargement avec plusieurs connexions
/// (`Some`), ou le laisse à WebView2 (`None`).
pub fn accel_decide(id: u32, req: Option<crate::accel::Request>, store: Arc<Mutex<Store>>, proxy: EventLoopProxy<UserEvent>) {
    let Some((args, deferral, taken)) = PENDING.with(|p| p.borrow_mut().remove(&id)) else { return };
    unsafe {
        // Le lien a mené à un site connu pour distribuer des virus.
        if req.as_ref().is_some_and(|r| crate::threats::blocked_url(&r.probe.url)) {
            taken.set(true);
            let _ = args.SetCancel(true);
            let _ = deferral.Complete();
            OPERATIONS.with(|ops| ops.borrow_mut().remove(&id));
            fail_download(&store, id, crate::threats::BAD_SITE);
            let _ = proxy.send_event(UserEvent::Downloads);
            return;
        }
        if let Some(req) = req {
            taken.set(true);
            let _ = args.SetCancel(true);
            let _ = deferral.Complete();
            OPERATIONS.with(|ops| ops.borrow_mut().remove(&id));
            store.lock().unwrap().set_download_accel(id);
            crate::accel::start(req, None, crate::accel_notify(store, proxy));
        } else {
            let _ = deferral.Complete();
        }
    }
}

/// Téléchargement refusé par Lynxi, avec la raison affichée dans la liste.
fn fail_download(store: &Arc<Mutex<Store>>, id: u32, why: &str) {
    let mut s = store.lock().unwrap();
    let lang = crate::i18n::resolve(&s.settings.language);
    s.set_download_error(id, crate::errors::friendly(&lang, why));
    s.finish_download(id, "failed", None);
}

/// Annule un téléchargement encore en cours de vérification.
pub fn cancel_pending(id: u32) -> bool {
    match PENDING.with(|p| p.borrow_mut().remove(&id)) {
        Some((args, deferral, taken)) => {
            taken.set(true);
            unsafe {
                let _ = args.SetCancel(true);
                let _ = deferral.Complete();
            }
            true
        }
        None => false,
    }
}

/// Pause / reprise d'un téléchargement fait par WebView2.
pub fn pause_download(id: u32, pause: bool) -> bool {
    OPERATIONS.with(|ops| match ops.borrow().get(&id) {
        Some(op) => unsafe { if pause { op.Pause().is_ok() } else { op.Resume().is_ok() } },
        None => false,
    })
}

/// La question vient d'être affichée pour ce téléchargement.
pub fn risky_shown(id: u64) {
    RISKY.with(|r| {
        if let Some(e) = r.borrow_mut().get_mut(&id) {
            e.2 = true;
        }
    });
}

/// Le bandeau a été fermé ou remplacé sans réponse : les programmes en attente sont annulés.
pub fn cancel_shown_risky() {
    let ids: Vec<u64> = RISKY.with(|r| r.borrow().iter().filter(|(_, e)| e.2).map(|(id, _)| *id).collect());
    for id in ids {
        answer_risky(id, false);
    }
}
static NEXT_PERM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Adresse sans sa fin « #… », jamais envoyée au serveur.
fn without_hash(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// PDF dont l'adresse ne finit pas par .pdf : repéré par son type (application/pdf)
/// et ouvert dans le lecteur de Lynxi.
fn setup_pdf(
    view: &wry::WebView,
    tab: u32,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    let wv = view.webview();
    // Adresse de la navigation en cours (page principale).
    let nav = Rc::new(RefCell::new(String::new()));
    let mut t1 = 0i64;
    let mut t2 = 0i64;
    unsafe {
        let n = nav.clone();
        wv.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    *n.borrow_mut() = pwstr(|u| args.Uri(u));
                }
                Ok(())
            })),
            &mut t1,
        )?;
        let Ok(wv2) = wv.cast::<ICoreWebView2_2>() else { return Ok(()) };
        wv2.add_WebResourceResponseReceived(
            &WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let uri = pwstr(|u| args.Request()?.Uri(u));
                // L'adresse demandée au serveur n'a pas la fin « #page=3 » de celle de la page : le lecteur la reçoit.
                let page = nav.borrow().clone();
                if uri.is_empty() || without_hash(&page) != without_hash(&uri) || !uri.starts_with("http") {
                    return Ok(());
                }
                let headers = args.Response()?.Headers()?;
                let header = |name: &str| pwstr(|v| headers.GetHeader(&windows_core::HSTRING::from(name), v)).to_ascii_lowercase();
                let pdf = header("content-type").starts_with("application/pdf");
                let attachment = header("content-disposition").starts_with("attachment");
                if pdf && !attachment && store.lock().unwrap().settings.pdf_viewer {
                    nav.borrow_mut().clear();
                    let _ = proxy.send_event(UserEvent::Pdf(tab, page));
                }
                Ok(())
            })),
            &mut t2,
        )?;
    }
    Ok(())
}

pub fn set_context_link(tab: u32, url: &str) {
    CONTEXT_LINK.with(|l| *l.borrow_mut() = Some((tab, url.to_string())));
}

/// Clic droit sur un lien : « Ouvrir dans un nouvel onglet » et « dans une nouvelle fenêtre », gérés par Lynxi.
/// WebView2 ne propose que sa propre « nouvelle fenêtre », et rien du tout quand une vidéo cache le lien
/// (aperçu des miniatures de YouTube) : le script de la page retrouve alors le lien dessous (`set_context_link`).
fn setup_context_menu(
    view: &wry::WebView,
    tab: u32,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    let wv = view.webview();
    let mut token = 0i64;
    unsafe {
        let env = wv.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment9>()?;
        wv.cast::<ICoreWebView2_11>()?.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let lang = crate::i18n::resolve(&store.lock().unwrap().settings.language);
                let target = args.ContextMenuTarget()?;
                // Lien trouvé par la page : utilisé une seule fois (un clic dans un cadre n'en envoie pas).
                let found = CONTEXT_LINK.with(|l| l.borrow_mut().take()).filter(|l| l.0 == tab).map(|l| l.1).unwrap_or_default();
                let mut has_link = BOOL::default();
                let _ = target.HasLinkUri(&mut has_link);
                let link = if has_link.as_bool() { pwstr(|p| target.LinkUri(p)) } else { String::new() };
                let url = if link.is_empty() { &found } else { &link };
                let res = add_link_items(&env, &args, url, &lang, tab, &proxy);
                if cfg!(debug_assertions) {
                    eprintln!("menu contextuel : lien « {link} » ({}), trouvé par la page « {found} », {res:?}", has_link.as_bool());
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

/// Met les deux lignes de Lynxi en haut du menu, à la place de celle de WebView2.
unsafe fn add_link_items(
    env: &ICoreWebView2Environment9,
    args: &ICoreWebView2ContextMenuRequestedEventArgs,
    url: &str,
    lang: &str,
    tab: u32,
    proxy: &EventLoopProxy<UserEvent>,
) -> windows_core::Result<()> {
    if !crate::openable(url) {
        return Ok(());
    }
    let items = args.MenuItems()?;
    let mut n = 0u32;
    items.Count(&mut n)?;
    for i in (0..n).rev() {
        let item = items.GetValueAtIndex(i)?;
        if pwstr(|p| item.Name(p)).starts_with("openLinkIn") {
            items.RemoveValueAtIndex(i)?;
        }
    }
    let labels = [("Ouvrir le lien dans un nouvel onglet", false), ("Ouvrir le lien dans une nouvelle fenêtre", true)];
    for (i, (label, window)) in labels.into_iter().enumerate() {
        let label = windows_core::HSTRING::from(crate::i18n::tr(lang, label, &[]));
        let item = env.CreateContextMenuItem(&label, None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
        let (p, url) = (proxy.clone(), url.to_string());
        let mut token = 0i64;
        item.add_CustomItemSelected(
            &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                let _ = p.send_event(UserEvent::OpenLink(tab, url.clone(), window));
                Ok(())
            })),
            &mut token,
        )?;
        items.InsertValueAtIndex(i as u32, &item)?;
    }
    if cfg!(debug_assertions) {
        let _ = items.Count(&mut n);
        let names: Vec<String> = (0..n).filter_map(|i| items.GetValueAtIndex(i).ok()).map(|i| pwstr(|p| i.Label(p))).collect();
        eprintln!("menu contextuel : {names:?}");
    }
    Ok(())
}

/// Réglages communs au profil : protection contre le pistage et thème des sites.
pub fn apply_profile(view: &wry::WebView, tracking: &str, scheme: &str) {
    unsafe {
        let Ok(profile) = view.webview().cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) else { return };
        if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
            let level = match tracking {
                "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                "balanced" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
                _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
            };
            let _ = p3.SetPreferredTrackingPreventionLevel(level);
        }
        let scheme = match scheme {
            "light" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            "dark" => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            _ => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        };
        let _ = profile.SetPreferredColorScheme(scheme);
    }
}

/// Répond à une autorisation demandée par un site.
pub fn answer_permission(id: u64, allow: bool) {
    if let Some((args, deferral)) = PERMS.with(|p| p.borrow_mut().remove(&id)) {
        unsafe {
            let state = if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY };
            let _ = args.SetState(state);
            let _ = deferral.Complete();
        }
    }
}

/// Caméra, micro, position, notifications… : Lynxi demande à l'utilisateur et retient son choix par site.
fn setup_permissions(
    view: &wry::WebView,
    tab: u32,
    private: bool,
    tor: bool,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    let wv = view.webview();
    let mut token = 0i64;
    unsafe {
        wv.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                args.PermissionKind(&mut kind)?;
                let kind = match kind {
                    COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
                    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
                    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "geolocation",
                    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
                    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
                    COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "midi",
                    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "downloads",
                    COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
                    COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
                    COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "windows",
                    _ => return Ok(()), // autres : comportement par défaut de WebView2
                };
                let Some(origin) = crate::passwords::origin_of(&pwstr(|u| args.Uri(u))) else { return Ok(()) };
                // Notifications demandées sans que l'utilisateur ait cliqué (sites de streaming, fausses alertes de virus) :
                // refusées sans rien afficher, comme dans Firefox. Rien n'est retenu : un clic pourra les redemander.
                let mut clicked = BOOL::default();
                let _ = args.IsUserInitiated(&mut clicked);
                if kind == "notifications" && !clicked.as_bool() && store.lock().unwrap().perm(&origin, kind).is_none() {
                    if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                        let _ = a3.SetSavesInProfile(false);
                    }
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    return Ok(());
                }
                // Lynxi retient lui-même les choix (WebView2 ne doit pas les enregistrer en plus).
                if let Ok(a3) = args.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                    let _ = a3.SetSavesInProfile(false);
                }
                // Onglet « autre pays » (Tor) : la position réelle ne doit jamais sortir.
                if tor && kind == "geolocation" {
                    args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    return Ok(());
                }
                // Onglet privé : un « Autoriser » retenu en navigation normale ne s'applique pas
                // (il faut redemander), un « Bloquer » si.
                let saved = store.lock().unwrap().perm(&origin, kind).filter(|allow| !private || !allow);
                if let Some(allow) = saved {
                    args.SetState(if allow { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })?;
                    return Ok(());
                }
                let deferral = args.GetDeferral()?;
                let id = NEXT_PERM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                PERMS.with(|p| p.borrow_mut().insert(id, (args.clone(), deferral)));
                let _ = proxy.send_event(UserEvent::Permission(tab, id, origin, kind.to_string()));
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

pub fn cancel_download(id: u32) -> bool {
    OPERATIONS.with(|ops| match ops.borrow().get(&id) {
        Some(op) => unsafe { op.Cancel().is_ok() },
        None => false,
    })
}

fn pwstr(f: impl FnOnce(*mut PWSTR) -> windows_core::Result<()>) -> String {
    let mut p = PWSTR::null();
    match f(&mut p) {
        Ok(()) => take_pwstr(p),
        Err(_) => String::new(),
    }
}

pub fn setup(
    view: &wry::WebView,
    tab: u32,
    private: bool,
    tor: bool,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    let wv = view.webview();
    unsafe {
        // Lynxi gère lui-même le zoom (Ctrl +/-, Ctrl+molette) et les raccourcis.
        let settings = wv.Settings()?;
        settings.SetIsZoomControlEnabled(false)?;
        // Aucun objet de Lynxi n'est donné aux pages : la porte reste fermée.
        settings.SetAreHostObjectsAllowed(false)?;
        if let Ok(s3) = settings.cast::<ICoreWebView2Settings3>() {
            s3.SetAreBrowserAcceleratorKeysEnabled(false)?;
        }

        // Mots de passe et formulaires.
        let (pw, af) = {
            let st = store.lock().unwrap();
            (st.settings.passwords, st.settings.autofill)
        };
        let _ = pw;
        apply_autofill(view, false, af);

        // Plein écran demandé par la page (vidéos).
        let p = proxy.clone();
        let mut token = 0i64;
        wv.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(s) = sender {
                    let mut on = BOOL::default();
                    s.ContainsFullScreenElement(&mut on)?;
                    let _ = p.send_event(UserEvent::PageFullscreen(tab, on.as_bool()));
                }
                Ok(())
            })),
            &mut token,
        )?;

        // Son : icône 🔊 sur l'onglet qui joue de l'audio.
        if let Ok(wv8) = wv.cast::<ICoreWebView2_8>() {
            let p = proxy.clone();
            let mut t = 0i64;
            wv8.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(s) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                        let mut on = BOOL::default();
                        s.IsDocumentPlayingAudio(&mut on)?;
                        let _ = p.send_event(UserEvent::Audio(tab, on.as_bool()));
                    }
                    Ok(())
                })),
                &mut t,
            )?;
        }

        // Protection contre le pistage (niveau choisi dans les paramètres) et thème clair/sombre des sites.
        let (level, scheme) = {
            let st = store.lock().unwrap();
            (st.settings.tracking.clone(), st.settings.color_scheme.clone())
        };
        apply_profile(view, &level, &scheme);

        if let Ok(wv15) = wv.cast::<ICoreWebView2_15>() {
            let p = proxy.clone();
            let mut t = 0i64;
            wv15.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(s) = sender {
                        send_icon(&s, tab, 3, &p);
                    }
                    Ok(())
                })),
                &mut t,
            )?;
        }

        // Fin de navigation : sert à proposer HTTP quand un site ne répond pas en HTTPS.
        let p = proxy.clone();
        let mut tn = 0i64;
        wv.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                // Même logo que la page d'avant (autre adresse du même site) : le moteur ne l'annonce pas une deuxième fois.
                if let Some(s) = sender {
                    send_icon(&s, tab, 3, &p);
                }
                if let Some(args) = args {
                    let mut ok = BOOL::default();
                    args.IsSuccess(&mut ok)?;
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    let _ = args.WebErrorStatus(&mut status);
                    let cancelled = status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
                        || status == COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED
                        || status == COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED;
                    let _ = p.send_event(UserEvent::NavDone(tab, ok.as_bool(), !ok.as_bool() && cancelled));
                }
                Ok(())
            })),
            &mut tn,
        )?;

        // Onglet « autre pays » : pas de lecteur PDF de Lynxi (il télécharge sans passer par Tor).
        if !tor {
            setup_pdf(view, tab, proxy.clone(), store.clone())?;
        }
        setup_permissions(view, tab, private, tor, proxy.clone(), store.clone())?;
        setup_adblock(view, tab, proxy.clone(), store.clone())?;
        setup_app_links(&wv, proxy.clone())?;
        // WebView2 trop ancien pour modifier son menu : il garde le sien.
        let menu = setup_context_menu(view, tab, proxy.clone(), store.clone());
        if cfg!(debug_assertions) {
            eprintln!("menu contextuel : {menu:?}");
        }

        setup_downloads(&wv, tab, private, tor, proxy, store)
    }
}

/// Liens « programme: » (ms-msdt:, search-ms:…) : ceux qui servent à installer des virus sont refusés sans question.
/// Les autres (discord:, steam:, mailto:…) gardent la question de WebView2.
fn setup_app_links(wv: &ICoreWebView2, proxy: EventLoopProxy<UserEvent>) -> windows_core::Result<()> {
    let Ok(wv18) = wv.cast::<ICoreWebView2_18>() else { return Ok(()) };
    let mut token = 0i64;
    unsafe {
        wv18.add_LaunchingExternalUriScheme(
            &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let uri = pwstr(|u| args.Uri(u));
                if crate::threats::dangerous_scheme(&uri) {
                    args.SetCancel(true)?;
                    let _ = proxy.send_event(UserEvent::AppLink(uri));
                }
                Ok(())
            })),
            &mut token,
        )
    }
}

/// Téléchargements d'une vue (onglet, panneau ou petite fenêtre).
fn setup_downloads(
    wv: &ICoreWebView2,
    tab: u32,
    private: bool,
    tor: bool,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    let mut token = 0i64;
    unsafe {
        let wv4: ICoreWebView2_4 = wv.cast()?;
        wv4.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(move |sender, args| {
                let Some(args) = args else { return Ok(()) };
                let op = args.DownloadOperation()?;
                let url = pwstr(|p| op.Uri(p));
                let path = pwstr(|p| args.ResultFilePath(p));
                let mut total = 0i64;
                let _ = op.TotalBytesToReceive(&mut total);

                // Cache la fenêtre de téléchargement d'Edge : Lynxi affiche la sienne.
                args.SetHandled(true)?;

                let id = store.lock().unwrap().start_download(url.clone(), path.clone(), total, private, tor);
                // Site connu pour distribuer des virus : rien n'est écrit sur le disque.
                if crate::threats::blocked_url(&url) {
                    args.SetCancel(true)?;
                    fail_download(&store, id, crate::threats::BAD_SITE);
                    let _ = proxy.send_event(UserEvent::Downloads);
                    return Ok(());
                }
                OPERATIONS.with(|ops| ops.borrow_mut().insert(id, op.clone()));
                let _ = proxy.send_event(UserEvent::Downloads);
                // Vrai quand Lynxi a repris le téléchargement avec son moteur accéléré : WebView2
                // l'annule alors de son côté, ce qui ne doit pas apparaître comme une annulation.
                let taken = Rc::new(Cell::new(false));

                // Gros fichier depuis un onglet normal : téléchargement accéléré (plusieurs connexions).
                // Jamais pour les onglets privés (rien ne doit rester sur le disque pour reprendre)
                // ni « autre pays » (tout doit passer par Tor, ce que seul WebView2 fait ici).
                let (on, connections) = {
                    let st = store.lock().unwrap();
                    (st.settings.dl_accel, st.settings.dl_connections.clamp(2, 16) as usize)
                };
                let web = url.starts_with("https://") || url.starts_with("http://");
                let accel = match sender {
                    Some(sender) if on && !private && !tor && web && total >= crate::accel::MIN_SIZE as i64 => Some(AccelCtx {
                        id,
                        url: url.clone(),
                        path: path.clone(),
                        total: total as u64,
                        connections,
                        sender,
                        taken: taken.clone(),
                        proxy: proxy.clone(),
                    }),
                    _ => None,
                };

                // Programme (.exe, .msi, script…) : on demande avant de le garder (et avant de
                // l'accélérer).
                if crate::risky_file(&path) {
                    let deferral = args.GetDeferral()?;
                    let rid = NEXT_PERM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    RISKY.with(|r| r.borrow_mut().insert(rid, (args.clone(), deferral, false, accel)));
                    let file = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let _ = proxy.send_event(UserEvent::RiskyDownload(tab, rid, file, crate::adblock::host_of(&url)));
                } else if let Some(ctx) = accel {
                    let deferral = args.GetDeferral()?;
                    begin_accel(args.clone(), deferral, ctx);
                }

                // Progression (limitée à ~5 mises à jour par seconde).
                let last = Rc::new(Cell::new(Instant::now()));
                let (st, px) = (store.clone(), proxy.clone());
                let tk = taken.clone();
                let mut t1 = 0i64;
                op.add_BytesReceivedChanged(
                    &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                        if tk.get() {
                            return Ok(());
                        }
                        if let Some(op) = op {
                            let (mut rec, mut tot) = (0i64, 0i64);
                            op.BytesReceived(&mut rec)?;
                            let _ = op.TotalBytesToReceive(&mut tot);
                            st.lock().unwrap().download_progress(id, rec, tot);
                            if last.get().elapsed().as_millis() >= 200 {
                                last.set(Instant::now());
                                let _ = px.send_event(UserEvent::Downloads);
                            }
                        }
                        Ok(())
                    })),
                    &mut t1,
                )?;

                // Fin du téléchargement (terminé, échoué ou annulé).
                let (st, px) = (store.clone(), proxy.clone());
                let mut t2 = 0i64;
                op.add_StateChanged(
                    &StateChangedEventHandler::create(Box::new(move |op, _| {
                        let Some(op) = op else { return Ok(()) };
                        if taken.get() {
                            return Ok(());
                        }
                        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                        op.State(&mut state)?;
                        if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS {
                            // Reprise après une pause.
                            let paused = st.lock().unwrap().download(id).map(|d| d.state == "paused").unwrap_or(false);
                            if paused {
                                st.lock().unwrap().set_download_paused(id, false);
                                let _ = px.send_event(UserEvent::Downloads);
                            }
                            return Ok(());
                        }
                        let path = pwstr(|p| op.ResultFilePath(p));
                        let result = if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                            // WebView2 a déjà fait passer l'antivirus de Windows.
                            if crate::threats::disguised_program(std::path::Path::new(&path)) {
                                let _ = std::fs::remove_file(&path);
                                fail_download(&st, id, crate::threats::DISGUISED);
                                "failed"
                            } else {
                                "done"
                            }
                        } else {
                            let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                            let _ = op.InterruptReason(&mut reason);
                            let mut can = BOOL::default();
                            let _ = op.CanResume(&mut can);
                            if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                                "canceled"
                            } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED || can.as_bool() {
                                // Pause demandée, ou connexion perdue : on pourra reprendre.
                                let mut s = st.lock().unwrap();
                                s.set_download_paused(id, true);
                                if reason != COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                                    let lang = crate::i18n::resolve(&s.settings.language);
                                    s.set_download_error(id, crate::errors::friendly(&lang, "connexion perdue"));
                                }
                                drop(s);
                                let _ = px.send_event(UserEvent::Downloads);
                                return Ok(());
                            } else {
                                // Cause de l'échec, en mots compréhensibles.
                                let mut s = st.lock().unwrap();
                                let lang = crate::i18n::resolve(&s.settings.language);
                                let why = crate::errors::webview_download_reason(reason.0);
                                s.set_download_error(id, crate::errors::friendly(&lang, why));
                                drop(s);
                                "failed"
                            }
                        };
                        st.lock().unwrap().finish_download(id, result, Some(path).filter(|p| !p.is_empty()));
                        OPERATIONS.with(|ops| ops.borrow_mut().remove(&id));
                        let _ = px.send_event(UserEvent::Downloads);
                        Ok(())
                    })),
                    &mut t2,
                )?;
                Ok(())
            })),
            &mut token,
        )?;
    }
    Ok(())
}

/// Fait vérifier un fichier par l'antivirus de Windows, comme le font les navigateurs (IAttachmentExecute).
/// Renvoie false s'il est refusé (Windows l'a alors souvent déjà effacé).
pub fn antivirus_accepts(path: &str, url: &str) -> bool {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{AttachmentServices, IAttachmentExecute};
    use windows_core::HSTRING;
    // Identifie Lynxi auprès de Windows.
    const LYNXI: windows_core::GUID = windows_core::GUID::from_u128(0x6f1d3c52_8a0e_4b7c_9d55_2e4a7b90c3f1);
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = CoCreateInstance::<_, IAttachmentExecute>(&AttachmentServices, None, CLSCTX_ALL).map(|a| {
            let _ = a.SetClientGuid(&LYNXI);
            let _ = a.SetLocalPath(&HSTRING::from(path));
            let _ = a.SetSource(&HSTRING::from(if url.starts_with("http") { url } else { "about:internet" }));
            a.Save()
        });
        if com.is_ok() {
            CoUninitialize();
        }
        match res {
            // Service indisponible : la protection en temps réel de Windows reste là.
            Err(_) => true,
            Ok(saved) => {
                // E_FAIL : virus trouvé. INET_E_SECURITY_PROBLEM : interdit par l'administrateur du PC.
                let refused = saved.err().is_some_and(|e| matches!(e.code().0 as u32, 0x8000_4005 | 0x800c_000e));
                !refused && std::path::Path::new(path).exists()
            }
        }
    }
}

// ----- Presse-papiers -----

thread_local! {
    static CLIPBOARD: RefCell<Option<(Arc<Mutex<Store>>, EventLoopProxy<UserEvent>)>> = const { RefCell::new(None) };
    /// Texte que l'utilisateur a choisi de remettre : plus jamais retiré.
    static CLIP_OK: RefCell<String> = const { RefCell::new(String::new()) };
    /// Fenêtre qui écoute le presse-papiers : il lui faut un propriétaire pour y écrire.
    static CLIP_WINDOW: Cell<isize> = const { Cell::new(0) };
    /// Petites fenêtres ouvertes par des sites (connexion Google…), par poignée de fenêtre.
    static POPUPS: RefCell<HashMap<isize, SmallWindow>> = RefCell::new(HashMap::new());
    /// Adresses http:// demandées dans ces fenêtres, à ouvrir en https:// (voir WM_UPGRADE).
    static UPGRADES: RefCell<HashMap<isize, String>> = RefCell::new(HashMap::new());
    /// Fuseau horaire du pays des onglets « autre pays », aussi pour leurs petites fenêtres.
    static TOR_TIMEZONE: RefCell<String> = const { RefCell::new(String::new()) };
    /// Pages en train de se fermer (voir retire) : (onglet, vue, depuis quand).
    static CLOSING: RefCell<Vec<(u32, wry::WebView, Instant)>> = const { RefCell::new(Vec::new()) };
    /// Fenêtre jamais affichée où elles attendent.
    static WAITING_ROOM: Cell<isize> = const { Cell::new(0) };
}

/// Surveille ce que les sites mettent dans le presse-papiers : une commande piégée (« colle ça dans Exécuter pour
/// prouver que tu n'es pas un robot ») est retirée avant de pouvoir être collée. Seulement quand Lynxi est au premier
/// plan : ce que tu copies dans un autre programme n'est jamais lu.
pub fn watch_clipboard(store: Arc<Mutex<Store>>, proxy: EventLoopProxy<UserEvent>) {
    use windows::Win32::System::DataExchange::AddClipboardFormatListener;
    use windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE;
    CLIPBOARD.with(|c| *c.borrow_mut() = Some((store, proxy)));
    unsafe {
        if let Some(h) = raw_window("", 0, (0, 0, 0, 0), Some(HWND_MESSAGE)) {
            let _ = AddClipboardFormatListener(h);
            CLIP_WINDOW.set(h.0 as isize);
        }
    }
}

/// La fenêtre au premier plan est-elle à Lynxi ?
pub fn in_front() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        pid == windows::Win32::System::Threading::GetCurrentProcessId()
    }
}

/// Un autre programme peut tenir le presse-papiers ouvert un court instant.
unsafe fn open_clipboard() -> bool {
    let owner = Some(CLIP_WINDOW.get()).filter(|h| *h != 0).map(|h| windows::Win32::Foundation::HWND(h as _));
    (0..5).any(|i| {
        windows::Win32::System::DataExchange::OpenClipboard(owner).is_ok() || {
            std::thread::sleep(std::time::Duration::from_millis(5 * i));
            false
        }
    })
}

unsafe fn clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    if !open_clipboard() {
        return None;
    }
    let text = GetClipboardData(13).ok().and_then(|h| {
        let g = HGLOBAL(h.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() {
            return None;
        }
        let max = (GlobalSize(g) / 2).min(20_001);
        let all = std::slice::from_raw_parts(p, max);
        let s = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
        let _ = GlobalUnlock(g);
        Some(s)
    });
    let _ = CloseClipboard();
    text
}

/// Remplace le contenu du presse-papiers ("" : le vide).
unsafe fn set_clipboard(text: &str) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    if !open_clipboard() {
        return false;
    }
    let mut ok = EmptyClipboard().is_ok();
    if ok && !text.is_empty() {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        ok = false;
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(g);
                ok = SetClipboardData(13, Some(HANDLE(g.0))).is_ok();
            }
        }
    }
    let _ = CloseClipboard();
    ok
}

/// « La remettre » : l'utilisateur connaît cette commande.
pub fn restore_clipboard(text: &str) {
    CLIP_OK.with(|c| *c.borrow_mut() = text.to_string());
    unsafe {
        set_clipboard(text);
    }
}

fn clipboard_changed() {
    CLIPBOARD.with(|c| {
        let c = c.borrow();
        let Some((store, proxy)) = c.as_ref() else { return };
        unsafe {
            if !store.lock().map(|s| s.settings.clipboard_guard).unwrap_or(false) {
                return;
            }
            let Some(text) = clipboard_text() else { return };
            if crate::threats::dangerous_command(&text) && CLIP_OK.with(|k| *k.borrow() != text) && set_clipboard("") {
                let _ = proxy.send_event(UserEvent::ClipboardTrap(text));
            }
        }
    });
}

// ----- Petites fenêtres -----

struct SmallWindow {
    /// Gardée ouverte tant que la fenêtre existe.
    view: wry::WebView,
    /// Onglet qui l'a ouverte.
    opener: u32,
    proxy: EventLoopProxy<UserEvent>,
}

const RETIRE_TIMER: usize = 2;
/// Message à une petite fenêtre : ouvrir l'adresse gardée dans UPGRADES.
const WM_UPGRADE: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
/// Temps laissé à une page pour finir ses derniers envois.
const RETIRE_TIME: std::time::Duration = std::time::Duration::from_millis(1500);

/// Fait quitter sa page à une vue qui va se fermer (page vide, sans son, sans « Quitter la page ? »).
fn leave_page(view: &wry::WebView) -> bool {
    set_muted(view, true);
    let wv = view.webview();
    unsafe {
        if let Ok(s) = wv.Settings() {
            let _ = s.SetAreDefaultScriptDialogsEnabled(false);
        }
        let mut token = 0i64;
        let _ = wv.add_ScriptDialogOpening(
            &ScriptDialogOpeningEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND::default();
                args.Kind(&mut kind)?;
                if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD { args.Accept() } else { Ok(()) }
            })),
            &mut token,
        );
        wv.Navigate(w!("about:blank")).is_ok()
    }
}

/// Ferme la vue d'un onglet. WebView2 plante (et toutes les fenêtres de Lynxi deviennent grises) quand une vue est
/// détruite alors que sa page travaille encore, comme celle de connexion de Google. La vue quitte donc d'abord sa page,
/// cachée hors de la fenêtre, et n'est détruite qu'un instant après.
pub fn retire(view: wry::WebView, id: u32) {
    use windows::Win32::UI::WindowsAndMessaging::SetTimer;
    let _ = view.set_visible(false);
    unsafe {
        let room = match WAITING_ROOM.get() {
            0 => raw_window("", 0, (0, 0, 0, 0), None).map(|h| h.0 as isize).unwrap_or(0),
            h => h,
        };
        WAITING_ROOM.set(room);
        // Hors de sa fenêtre, qui peut se fermer avant elle.
        if room == 0 || view.reparent(room).is_err() || !leave_page(&view) {
            return;
        }
        if SetTimer(Some(windows::Win32::Foundation::HWND(room as _)), RETIRE_TIMER, 250, None) != 0 {
            CLOSING.with(|c| c.borrow_mut().push((id, view, Instant::now())));
        }
    }
}

/// L'onglet va recevoir une nouvelle vue : l'ancienne ne doit plus rien envoyer en son nom.
pub fn finish_retired(id: u32) {
    close_retired(|i, _| i == id);
}

/// Détruit les vues choisies. Renvoie true s'il n'en reste plus.
fn close_retired(which: impl Fn(u32, Instant) -> bool) -> bool {
    let (gone, empty) = CLOSING.with(|c| {
        let mut c = c.borrow_mut();
        let (gone, stay): (Vec<_>, Vec<_>) = c.drain(..).partition(|(id, _, since)| which(*id, *since));
        *c = stay;
        (gone, c.is_empty())
    });
    // Hors de l'emprunt : la destruction envoie des messages aux fenêtres.
    drop(gone);
    empty
}

/// Fenêtre simple de Windows : les petites fenêtres des sites et l'écoute du presse-papiers.
unsafe fn raw_window(title: &str, style: u32, (x, y, w, h): (i32, i32, i32, i32), parent: Option<windows::Win32::Foundation::HWND>) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_CLIPBOARDUPDATE => {
                // Un court instant plus tard : le programme qui copie rouvre souvent le presse-papiers juste après,
                // et sa copie échouerait si Lynxi le tenait à ce moment-là.
                if in_front() {
                    SetTimer(Some(h), 1, 150, None);
                }
                return LRESULT(0);
            }
            // La petite fenêtre a elle-même demandé une fenêtre (voir watch_again).
            WM_APP => {
                if let Some(wv) = POPUPS.with(|p| p.borrow().get(&(h.0 as isize)).map(|p| p.view.webview())) {
                    watch_again(&wv);
                }
                return LRESULT(0);
            }
            WM_UPGRADE => {
                let url = UPGRADES.with(|u| u.borrow_mut().remove(&(h.0 as isize)));
                let wv = POPUPS.with(|p| p.borrow().get(&(h.0 as isize)).map(|p| p.view.webview()));
                if let (Some(url), Some(wv)) = (url, wv) {
                    let _ = wv.Navigate(&windows_core::HSTRING::from(url));
                }
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == RETIRE_TIMER => {
                if close_retired(|_, since| since.elapsed() >= RETIRE_TIME) {
                    let _ = KillTimer(Some(h), RETIRE_TIMER);
                }
                return LRESULT(0);
            }
            WM_TIMER => {
                let _ = KillTimer(Some(h), 1);
                clipboard_changed();
                return LRESULT(0);
            }
            WM_CLOSE => {
                // La vue d'abord (hors de l'emprunt : sa fermeture envoie des messages à la fenêtre).
                let popup = POPUPS.with(|p| p.borrow_mut().remove(&(h.0 as isize)));
                UPGRADES.with(|u| u.borrow_mut().remove(&(h.0 as isize)));
                let from = popup.as_ref().map(|p| (p.opener, p.proxy.clone()));
                drop(popup);
                let _ = DestroyWindow(h);
                if let Some((opener, proxy)) = from {
                    let _ = proxy.send_event(UserEvent::PopupClosed(opener, true));
                }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(h, msg, wp, lp)
    }
    let module = GetModuleHandleW(None).ok()?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: module.into(),
        lpszClassName: w!("LynxiPopup"),
        // Icône de Lynxi (assets/lynxi.rc).
        hIcon: LoadIconW(Some(module.into()), windows_core::PCWSTR(1 as _)).unwrap_or_default(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        ..Default::default()
    };
    RegisterClassW(&class); // déjà faite : sans effet
    CreateWindowExW(WINDOW_EX_STYLE(0), w!("LynxiPopup"), &windows_core::HSTRING::from(title), WINDOW_STYLE(style), x, y, w, h, parent, None, Some(module.into()), None).ok()
}

/// Vraie petite fenêtre demandée par un site (« Se connecter avec Google »), liée à la page qui l'ouvre. Contrairement
/// à celle de WebView2, elle bloque les sites dangereux et les pubs, et demande avant de garder un programme. Son
/// titre montre le site affiché. None si elle n'a pas pu être créée.
#[allow(clippy::too_many_arguments)]
pub fn popup(url: &str, opener: u32, features: wry::NewWindowFeatures, private: bool, tor: bool, store: Arc<Mutex<Store>>, proxy: EventLoopProxy<UserEvent>) -> Option<ICoreWebView2> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use wry::raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
    use wry::{WebViewBuilder, WebViewBuilderExtWindows};
    struct Raw(HWND);
    impl HasWindowHandle for Raw {
        fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
            let h = Win32WindowHandle::new(std::num::NonZeroIsize::new(self.0 .0 as isize).ok_or(HandleError::Unavailable)?);
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(h)) })
        }
    }
    // Numéro à part : ces fenêtres ne sont pas des onglets.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(crate::POPUP_BASE);
    if POPUPS.with(|p| p.borrow().len()) >= 6 {
        return None;
    }
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // Page vide que l'autre page remplit elle-même : c'est ce site-là qui parle.
    let from = crate::adblock::host_of(&pwstr(|u| unsafe { features.opener.webview.Source(u) }));
    let size = features.size.unwrap_or(wry::dpi::LogicalSize::new(500.0, 650.0));
    let width = size.width.clamp(360.0, 2000.0);
    // Ce qui tient dans la barre de titre, à côté des boutons : Windows couperait la fin, qui dit à qui est le site.
    let room = ((width - 170.0) / 7.5) as usize;
    let site = move |u: &str| {
        let host = if u.starts_with("http") { crate::adblock::host_of(u) } else { from.clone() };
        if host.is_empty() { "Lynxi".to_string() } else { format!("{} - Lynxi", crate::host_end(&host, room.min(48))) }
    };
    unsafe {
        let front = GetForegroundWindow();
        let scale = windows::Win32::UI::HiDpi::GetDpiForWindow(front).max(96) as f64 / 96.0;
        let style = WS_OVERLAPPEDWINDOW;
        let mut r = RECT { left: 0, top: 0, right: (width * scale) as i32, bottom: (size.height.clamp(200.0, 1400.0) * scale) as i32 };
        let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        // Au milieu de la fenêtre de Lynxi (la page ne choisit pas l'endroit : elle pourrait la cacher).
        let mut f = RECT::default();
        let _ = GetWindowRect(front, &mut f);
        let at = (((f.left + f.right - w) / 2).max(0), ((f.top + f.bottom - h) / 2).max(0));
        let hwnd = raw_window(&site(url), style.0, (at.0, at.1, w, h), None)?;
        let close = move || {
            let _ = PostMessageW(Some(HWND(hwnd.0)), WM_CLOSE, WPARAM(0), LPARAM(0));
        };
        let (px, px2) = (proxy.clone(), proxy.clone());
        let raw = Raw(hwnd);
        let (protect, st) = {
            let s = store.lock().unwrap();
            (crate::protect_js(&s.settings), store.clone())
        };
        // Sites déjà essayés en https:// : s'ils renvoient vers http://, ils ne fonctionnent qu'ainsi.
        let tried = RefCell::new(std::collections::HashSet::new());
        let view = WebViewBuilder::new()
            .with_environment(features.opener.environment.clone())
            .with_incognito(private)
            .with_initialization_script_for_main_only(protect, false)
            .with_navigation_handler(move |u| {
                if let Some(rest) = u.strip_prefix("http://").filter(|_| !crate::is_local_host(&u)) {
                    let host = crate::adblock::host_of(&u);
                    let wanted = {
                        let s = st.lock().unwrap();
                        s.settings.https_only && !s.http_ok.contains(&host)
                    };
                    if wanted && !crate::threats::blocked_url(&u) && tried.borrow_mut().insert(host) {
                        UPGRADES.with(|p| p.borrow_mut().insert(hwnd.0 as isize, format!("https://{rest}")));
                        let _ = PostMessageW(Some(HWND(hwnd.0)), WM_UPGRADE, WPARAM(0), LPARAM(0));
                        return false;
                    }
                }
                if crate::threats::blocked_url(&u) {
                    close();
                    let _ = px.send_event(UserEvent::NewTab(opener, u));
                    return false;
                }
                true
            })
            .with_on_page_load_handler(move |_, u| {
                let _ = SetWindowTextW(hwnd, &windows_core::HSTRING::from(site(&u)));
            })
            .with_new_window_req_handler(move |u, _| {
                let _ = px2.send_event(UserEvent::NewTab(opener, u));
                let _ = PostMessageW(Some(HWND(hwnd.0)), WM_APP, WPARAM(0), LPARAM(0));
                wry::NewWindowResponse::Deny
            })
            .build(&raw);
        let view = match view {
            Ok(v) => v,
            Err(e) => {
                eprintln!("petite fenêtre impossible : {e}");
                let _ = DestroyWindow(hwnd);
                return None;
            }
        };
        watch_engine(&view, format!("petite fenêtre {id}"), None);
        // Comme dans un onglet : Google refuse sinon la connexion, et l'heure du PC trahirait le vrai pays.
        hide_webview_brand(&view);
        if tor {
            set_timezone(&view, &TOR_TIMEZONE.with(|t| t.borrow().clone()));
        }
        let wv = view.webview();
        let mut token = 0i64;
        let _ = wv.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                close();
                Ok(())
            })),
            &mut token,
        );
        let _ = setup_permissions(&view, id, private, tor, proxy.clone(), store.clone());
        let _ = setup_adblock(&view, id, proxy.clone(), store.clone());
        let _ = setup_app_links(&wv, proxy.clone());
        let _ = setup_downloads(&wv, id, private, tor, proxy.clone(), store);
        POPUPS.with(|p| p.borrow_mut().insert(hwnd.0 as isize, SmallWindow { view, opener, proxy }));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        Some(wv)
    }
}

/// La page affichée a-t-elle une page précédente dans cette vue ?
pub fn can_go_back(view: &wry::WebView) -> bool {
    let mut yes = BOOL::default();
    unsafe { view.webview().CanGoBack(&mut yes).is_ok() && yes.as_bool() }
}

/// Windows a installé une version plus récente du moteur : ses failles corrigées ne le sont dans Lynxi qu'une fois relancé.
pub fn watch_engine_update(view: &wry::WebView, proxy: EventLoopProxy<UserEvent>) {
    let mut token = 0i64;
    unsafe {
        let _ = view.environment().add_NewBrowserVersionAvailable(
            &NewBrowserVersionAvailableEventHandler::create(Box::new(move |_, _| {
                let _ = proxy.send_event(UserEvent::EngineUpdated);
                Ok(())
            })),
            &mut token,
        );
    }
}

/// Redemande le logo d'un onglet (voir send_icon).
pub fn icon_again(view: &wry::WebView, tab: u32, tries: u8, proxy: &EventLoopProxy<UserEvent>) {
    send_icon(&view.webview(), tab, tries, proxy);
}

/// Logo du site, demandé au moteur : il l'a déjà chargé avec les cookies et les protections de cet onglet.
///
/// Sans logo, ou tant qu'il charge, le moteur donne un globe noir, illisible sur un thème sombre : il est reconnu grâce
/// aux pages qui n'ont pas de logo, jamais affiché, et le vrai est redemandé un peu plus tard (`tries` fois au plus).
fn send_icon(wv: &ICoreWebView2, tab: u32, tries: u8, proxy: &EventLoopProxy<UserEvent>) {
    use base64::Engine;
    let Ok(wv15) = wv.cast::<ICoreWebView2_15>() else { return };
    let none = pwstr(|u| unsafe { wv15.FaviconUri(u) }).is_empty();
    if none && GLOBE.with(|g| !g.borrow().is_empty()) {
        return;
    }
    let p = proxy.clone();
    unsafe {
        let _ = wv15.GetFavicon(
            COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
            &GetFaviconCompletedHandler::create(Box::new(move |err, stream| {
                let (Ok(()), Some(stream)) = (err, stream) else { return Ok(()) };
                let (mut png, mut buf) = (Vec::new(), [0u8; 4096]);
                while png.len() < 200_000 {
                    let mut n = 0u32;
                    if stream.Read(buf.as_mut_ptr() as _, buf.len() as u32, Some(&mut n)).is_err() || n == 0 {
                        break;
                    }
                    png.extend_from_slice(&buf[..n as usize]);
                }
                if none {
                    GLOBE.with(|g| *g.borrow_mut() = png);
                } else if GLOBE.with(|g| *g.borrow() == png) {
                    if tries > 0 {
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(1200));
                            let _ = p.send_event(UserEvent::IconAgain(tab, tries - 1));
                        });
                    }
                } else if png.starts_with(b"\x89PNG") {
                    let data = base64::engine::general_purpose::STANDARD.encode(&png);
                    let _ = p.send_event(UserEvent::Icon(tab, format!("data:image/png;base64,{data}")));
                }
                Ok(())
            })),
        );
    }
}

/// Note l'arrêt d'un processus du moteur (WebView2). Quand le principal s'arrête, toutes ses vues deviennent grises et
/// le restent : `gone` est envoyé pour que Lynxi les recrée.
pub fn watch_engine(view: &wry::WebView, name: String, gone: Option<(EventLoopProxy<UserEvent>, UserEvent)>) {
    unsafe {
        let mut token = 0i64;
        let _ = view.webview().add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                let (mut reason, mut code, mut module) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32, String::new());
                if let Ok(a) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                    let _ = a.Reason(&mut reason);
                    let _ = a.ExitCode(&mut code);
                }
                if let Ok(a) = args.cast::<ICoreWebView2ProcessFailedEventArgs3>() {
                    // Le nom du fichier seulement : son dossier peut contenir le nom de l'utilisateur.
                    module = pwstr(|m| a.FailureSourceModulePath(m)).rsplit(['\\', '/']).next().unwrap_or("").to_string();
                }
                crate::crash::engine(&format!("{name} : type {}, raison {}, code 0x{code:08x}, module « {module} »", kind.0, reason.0));
                if let Some((proxy, ev)) = gone.as_ref().filter(|_| kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED) {
                    let _ = proxy.send_event(ev.clone());
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

/// Ferme les petites fenêtres encore ouvertes (Lynxi se ferme, ou le moteur s'est arrêté).
pub fn close_popups() {
    close_retired(|_, _| true);
    let all = POPUPS.with(|p| std::mem::take(&mut *p.borrow_mut()));
    for (h, popup) in all {
        drop(popup);
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(windows::Win32::Foundation::HWND(h as _));
        }
    }
}

/// Coupe ou rétablit le son d'un onglet.
pub fn set_muted(view: &wry::WebView, muted: bool) {
    unsafe {
        if let Ok(wv8) = view.webview().cast::<ICoreWebView2_8>() {
            let _ = wv8.SetIsMuted(muted);
        }
    }
}

/// « Enregistrer la page sous » de WebView2 (Ctrl+S) : page complète, HTML seul ou MHTML.
/// Renvoie false si cette version de WebView2 ne le permet pas.
pub fn save_page(view: &wry::WebView) -> bool {
    unsafe {
        match view.webview().cast::<ICoreWebView2_25>() {
            Ok(w) => w.ShowSaveAsUI(&ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())))).is_ok(),
            Err(_) => false,
        }
    }
}

/// Onglet caché : WebView2 réduit sa mémoire. Onglet visible : mémoire normale.
pub fn set_background(view: &wry::WebView, background: bool) {
    let level = if background { wry::MemoryUsageLevel::Low } else { wry::MemoryUsageLevel::Normal };
    let _ = view.set_memory_usage_level(level);
}

/// Met un onglet caché en pause, sauf s'il joue du son. Renvoie true si la mise en veille est demandée.
pub fn try_suspend(view: &wry::WebView) -> bool {
    let wv = view.webview();
    unsafe {
        if let Ok(w8) = wv.cast::<ICoreWebView2_8>() {
            let mut playing = BOOL::default();
            if w8.IsDocumentPlayingAudio(&mut playing).is_ok() && playing.as_bool() {
                return false;
            }
        }
        match wv.cast::<ICoreWebView2_3>() {
            Ok(w3) => w3.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))).is_ok(),
            Err(_) => false,
        }
    }
}

/// Active ou non l'enregistrement des mots de passe et le remplissage des formulaires.
pub fn apply_autofill(view: &wry::WebView, passwords: bool, autofill: bool) {
    unsafe {
        if let Ok(s4) = view.webview().Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            let _ = s4.SetIsPasswordAutosaveEnabled(passwords);
            let _ = s4.SetIsGeneralAutofillEnabled(autofill);
        }
    }
}

/// Efface les mots de passe enregistrés et/ou les données de formulaires.
pub fn clear_saved(view: &wry::WebView, passwords: bool, autofill: bool) {
    let mut kinds = 0;
    if passwords {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0;
    }
    if autofill {
        kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0;
    }
    unsafe {
        let profile = view
            .webview()
            .cast::<ICoreWebView2_13>()
            .and_then(|w| w.Profile())
            .and_then(|p| p.cast::<ICoreWebView2Profile2>());
        if let Ok(p) = profile {
            let _ = p.ClearBrowsingData(
                COREWEBVIEW2_BROWSING_DATA_KINDS(kinds),
                &ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))),
            );
        }
    }
}

/// Demande à WebView2 de montrer à Lynxi les requêtes de cette vue (sauf vidéos et polices, pour ne pas ralentir la
/// lecture).
unsafe fn watch_requests(wv: &ICoreWebView2) -> windows_core::Result<()> {
    if crate::measuring_without("requests") {
        return Ok(());
    }
    for ctx in [
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_OTHER,
    ] {
        // L'ancien appel ne voit pas les requêtes des cadres d'autres sites (lecteurs intégrés, pubs) :
        // celui-ci les couvre. WebView2 trop ancien pour lui : l'ancien appel, comme avant.
        let all_frames = wv.cast::<ICoreWebView2_22>().and_then(|w| {
            // Retiré puis remis : remis seul, un filtre que WebView2 croit déjà en place ne changerait rien.
            let _ = w.RemoveWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), ctx, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT);
            w.AddWebResourceRequestedFilterWithRequestSourceKinds(w!("*"), ctx, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT)
        });
        if all_frames.is_err() {
            wv.AddWebResourceRequestedFilter(w!("*"), ctx)?;
        }
    }
    Ok(())
}

/// Quand une fenêtre demandée par une page est refusée (Lynxi l'ouvre dans un onglet) ou se ferme, WebView2 cesse de
/// montrer à Lynxi les requêtes de cette page : plus de bloqueur, plus de sites dangereux arrêtés, plus de pages
/// internes dans cet onglet. On le lui redemande.
pub fn watch_tab_again(view: &wry::WebView) {
    watch_again(&view.webview());
}

/// Titre de la page affichée.
pub fn page_title(view: &wry::WebView) -> String {
    let wv = view.webview();
    pwstr(|t| unsafe { wv.DocumentTitle(t) })
}

fn watch_again(wv: &ICoreWebView2) {
    unsafe {
        // Celui des pages internes (posé par wry à la création de la vue).
        if let Ok(w) = wv.cast::<ICoreWebView2_22>() {
            let (all, kinds) = (COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL);
            let _ = w.RemoveWebResourceRequestedFilterWithRequestSourceKinds(w!("http://lynxi.*"), all, kinds);
            let _ = w.AddWebResourceRequestedFilterWithRequestSourceKinds(w!("http://lynxi.*"), all, kinds);
        }
        let _ = watch_requests(wv);
    }
}

/// Bloqueur : intercepte les requêtes (scripts, images, iframes…) vers les domaines de pub.
fn setup_adblock(
    view: &wry::WebView,
    tab: u32,
    proxy: EventLoopProxy<UserEvent>,
    store: Arc<Mutex<Store>>,
) -> windows_core::Result<()> {
    use crate::adblock;
    let wv = view.webview();
    let env = view.environment();
    let main_nav = Rc::new(RefCell::new(String::new()));
    let gpc = store.lock().unwrap().settings.gpc;
    unsafe {
        watch_requests(&wv)?;

        // Nouvelle page : on remet le compteur à zéro et on retient son adresse
        // (une page que l'utilisateur ouvre lui-même n'est jamais bloquée).
        // Une page qui envoie l'onglet vers une pub (redirection forcée, « tab-under » des sites de
        // streaming) est arrêtée, sauf si c'est Lynxi qui a demandé la navigation.
        let (nav, p, st) = (main_nav.clone(), proxy.clone(), store.clone());
        let from_lynxi = Cell::new(false);
        let mut t0 = 0i64;
        wv.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let uri = pwstr(|u| args.Uri(u));
                let mut redirected = BOOL::default();
                let _ = args.IsRedirected(&mut redirected);
                // Une redirection du serveur garde l'origine de la navigation qu'elle prolonge.
                if !redirected.as_bool() {
                    from_lynxi.set(adblock::take_expected(tab));
                }
                let page = pwstr(|u| sender.Source(u));
                if !from_lynxi.get() && uri.starts_with("http") && page.starts_with("http") {
                    let (host, top_host) = (adblock::host_of(&uri), adblock::host_of(&page));
                    if adblock::blocks_page(&host, &top_host) {
                        let mut s = st.lock().unwrap();
                        if s.adblock_on(&top_host) {
                            s.record_block(&host);
                            drop(s);
                            args.SetCancel(true)?;
                            let _ = p.send_event(UserEvent::Blocked(tab, adblock::count_block(tab)));
                            return Ok(());
                        }
                    }
                }
                *nav.borrow_mut() = uri;
                adblock::reset_count(tab);
                crate::video::forget_media(tab);
                let _ = p.send_event(UserEvent::Blocked(tab, 0));
                Ok(())
            })),
            &mut t0,
        )?;

        let mut t1 = 0i64;
        wv.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                let request = args.Request()?;
                let uri = pwstr(|u| request.Uri(u));
                if !uri.starts_with("http") {
                    return Ok(());
                }
                // Global Privacy Control et Do Not Track : « ne vendez pas et ne partagez pas mes données ».
                if gpc {
                    if let Ok(h) = request.Headers() {
                        let _ = h.SetHeader(w!("Sec-GPC"), w!("1"));
                        let _ = h.SetHeader(w!("DNT"), w!("1"));
                    }
                }
                let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                args.ResourceContext(&mut ctx)?;
                let host = adblock::host_of(&uri);
                if ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && without_hash(&main_nav.borrow()) == without_hash(&uri) && !crate::threats::blocked(&host) {
                    return Ok(());
                }
                let source = pwstr(|u| sender.Source(u));
                let top_host = adblock::host_of(&source);
                // Script, cadre ou image d'un site dangereux, ou tentative d'atteindre la box et les appareils de la
                // maison : toujours refusé, même là où le bloqueur de pubs est désactivé.
                let danger = crate::threats::blocked(&host);
                if danger || crate::threats::reaches_home(&top_host, &host) {
                    if danger {
                        store.lock().unwrap().record_threat();
                    }
                    let resp = env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                    args.SetResponse(&resp)?;
                    let _ = proxy.send_event(UserEvent::Blocked(tab, adblock::count_block(tab)));
                    return Ok(());
                }
                // Requête d'un cadre d'un autre site (lecteur intégré…) : elle est jugée par rapport à ce cadre, donné
                // par le Referer, sinon un lecteur YouTube serait un « site tiers » pour ses propres fichiers.
                // Pas pour les images et les styles : leur Referer peut être une feuille de style.
                let from_frame = if matches!(ctx, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET) {
                    String::new()
                } else {
                    request.Headers().map(|h| pwstr(|v| h.GetHeader(w!("Referer"), v))).unwrap_or_default()
                };
                let source = if from_frame.starts_with("http") { from_frame } else { source };
                let source_host = adblock::host_of(&source);
                // Listes de filtres (EasyList, uBlock…) d'abord : une exception « @@ » laisse passer,
                // une règle bloque, même sur le site lui-même (« /ads/banner.js »).
                let kind = match ctx {
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                    _ => "other",
                };
                let block = match crate::filters::check(&uri, &source, kind) {
                    Some(b) => b,
                    None => !adblock::same_site(&host, &source_host) && adblock::is_blocked(&host),
                };
                if !block {
                    // Flux vidéo demandé par la page ou un lecteur intégré : gardé pour « Télécharger la vidéo ».
                    crate::video::saw_request(tab, &uri, &source);
                    return Ok(());
                }
                {
                    let mut st = store.lock().unwrap();
                    if !st.adblock_on(&top_host) {
                        return Ok(());
                    }
                    st.record_block(&host);
                }
                let resp = env.CreateWebResourceResponse(None, 403, w!("Blocked"), w!(""))?;
                args.SetResponse(&resp)?;
                let _ = proxy.send_event(UserEvent::Blocked(tab, adblock::count_block(tab)));
                Ok(())
            })),
            &mut t1,
        )?;
    }
    Ok(())
}

/// Capture d'écran de l'onglet : zone visible, ou page entière (`full`).
/// L'image est enregistrée dans Images\Lynxi ; le résultat est envoyé par UserEvent::Screenshot.
pub fn screenshot(view: &wry::WebView, full: bool, proxy: EventLoopProxy<UserEvent>) {
    let wv = view.webview();
    let capture = move |wv: ICoreWebView2, params: String, proxy: EventLoopProxy<UserEvent>| unsafe {
        let p = proxy.clone();
        let res = wv.CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Page.captureScreenshot"),
            &windows_core::HSTRING::from(params),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                let result = err
                    .map_err(|e| e.to_string())
                    .and_then(|_| save_png(&json));
                let _ = p.send_event(UserEvent::Screenshot(result));
                Ok(())
            })),
        );
        if let Err(e) = res {
            let _ = proxy.send_event(UserEvent::Screenshot(Err(e.to_string())));
        }
    };
    if !full {
        capture(wv, r#"{"format":"png"}"#.into(), proxy);
        return;
    }
    // Page entière : on demande d'abord la taille du contenu.
    let wv2 = wv.clone();
    let p = proxy.clone();
    let res = unsafe {
        wv.CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Page.getLayoutMetrics"),
            &windows_core::HSTRING::from("{}"),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, json| {
                let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let size = &v["cssContentSize"];
                let w = size["width"].as_f64().unwrap_or(1280.0).min(8000.0);
                let h = size["height"].as_f64().unwrap_or(800.0).min(16000.0);
                let params = serde_json::json!({
                    "format": "png", "captureBeyondViewport": true,
                    "clip": { "x": 0, "y": 0, "width": w, "height": h, "scale": 1 }
                });
                capture(wv2.clone(), params.to_string(), p.clone());
                Ok(())
            })),
        )
    };
    if let Err(e) = res {
        let _ = proxy.send_event(UserEvent::Screenshot(Err(e.to_string())));
    }
}

fn save_png(json: &str) -> std::result::Result<String, String> {
    use base64::Engine;
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let data = v["data"].as_str().ok_or("pas d'image")?;
    let png = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| e.to_string())?;
    let dir = std::env::var_os("USERPROFILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Pictures")
        .join("Lynxi");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name = format!(
        "Lynxi {:04}-{:02}-{:02} {:02}-{:02}-{:02}.png",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let path = dir.join(name);
    std::fs::write(&path, png).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

// ----- Extensions -----

fn profile7(view: &wry::WebView) -> windows_core::Result<ICoreWebView2Profile7> {
    unsafe { view.webview().cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile7>() }
}

/// Charge une extension décompressée dans le profil.
pub fn add_extension(view: &wry::WebView, path: &std::path::Path, proxy: EventLoopProxy<UserEvent>) {
    let p = proxy.clone();
    let res = (|| unsafe {
        let profile = profile7(view)?;
        let path = windows_core::HSTRING::from(path.as_os_str());
        profile.AddBrowserExtension(
            &path,
            &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |err, ext| {
                let msg = match (err, ext) {
                    (Ok(()), Some(ext)) => Ok(pwstr(|v| ext.Name(v))),
                    (Err(e), _) => Err(e.message().to_string()),
                    _ => Err(String::new()),
                };
                let _ = p.send_event(UserEvent::ExtAdded(msg));
                Ok(())
            })),
        )
    })();
    if let Err(e) = res {
        let _ = proxy.send_event(UserEvent::ExtAdded(Err(e.message().to_string())));
    }
}

/// Liste les extensions chargées : (identifiant, nom, activée).
pub fn list_extensions(view: &wry::WebView, proxy: EventLoopProxy<UserEvent>) {
    unsafe {
        let Ok(profile) = profile7(view) else { return };
        let _ = profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            if let Some(list) = list {
                let mut n = 0u32;
                list.Count(&mut n)?;
                for i in 0..n {
                    let e = list.GetValueAtIndex(i)?;
                    let mut on = BOOL::default();
                    let _ = e.IsEnabled(&mut on);
                    out.push((pwstr(|v| e.Id(v)), pwstr(|v| e.Name(v)), on.as_bool()));
                }
            }
            let _ = proxy.send_event(UserEvent::ExtList(out));
            Ok(())
        })));
    }
}

/// Active, désactive (Some) ou supprime (None) une extension, puis relance la liste.
pub fn change_extension(view: &wry::WebView, id: String, enable: Option<bool>, proxy: EventLoopProxy<UserEvent>) {
    unsafe {
        let Ok(profile) = profile7(view) else { return };
        let _ = profile.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, list| {
            let Some(list) = list else { return Ok(()) };
            let mut n = 0u32;
            list.Count(&mut n)?;
            for i in 0..n {
                let e = list.GetValueAtIndex(i)?;
                if pwstr(|v| e.Id(v)) != id {
                    continue;
                }
                let p = proxy.clone();
                match enable {
                    Some(on) => {
                        e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                            let _ = p.send_event(UserEvent::ExtChanged);
                            Ok(())
                        })))?;
                    }
                    None => {
                        e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                            let _ = p.send_event(UserEvent::ExtChanged);
                            Ok(())
                        })))?;
                    }
                }
                return Ok(());
            }
            let _ = proxy.send_event(UserEvent::ExtChanged);
            Ok(())
        })));
    }
}

// ----- Gestionnaire des tâches -----

/// Processus de WebView2 : (pid, type, adresses des pages principales, mémoire privée en octets).
pub fn process_infos(view: &wry::WebView, proxy: EventLoopProxy<UserEvent>) {
    unsafe {
        let Ok(env) = view.environment().cast::<ICoreWebView2Environment13>() else { return };
        let _ = env.GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
            let mut out = Vec::new();
            if let Some(list) = list {
                let mut n = 0u32;
                list.Count(&mut n)?;
                for i in 0..n {
                    let info = list.GetValueAtIndex(i)?;
                    let pi = info.ProcessInfo()?;
                    let mut pid = 0i32;
                    pi.ProcessId(&mut pid)?;
                    let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
                    pi.Kind(&mut kind)?;
                    let kind = match kind {
                        COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser",
                        COREWEBVIEW2_PROCESS_KIND_GPU => "gpu",
                        COREWEBVIEW2_PROCESS_KIND_RENDERER => "renderer",
                        COREWEBVIEW2_PROCESS_KIND_UTILITY => "utility",
                        _ => "other",
                    };
                    let mut urls = Vec::new();
                    if let Ok(frames) = info.AssociatedFrameInfos() {
                        if let Ok(it) = frames.GetIterator() {
                            let mut has = BOOL::default();
                            let _ = it.HasCurrent(&mut has);
                            while has.as_bool() {
                                if let Ok(f) = it.GetCurrent() {
                                    let main = f.cast::<ICoreWebView2FrameInfo2>().ok().map(|f2| {
                                        let mut k = COREWEBVIEW2_FRAME_KIND::default();
                                        let _ = f2.FrameKind(&mut k);
                                        k == COREWEBVIEW2_FRAME_KIND_MAIN_FRAME
                                    });
                                    if main != Some(false) {
                                        urls.push(pwstr(|v| f.Source(v)));
                                    }
                                }
                                if it.MoveNext(&mut has).is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    out.push((pid as u32, kind.to_string(), urls, process_memory(pid as u32)));
                }
            }
            let _ = proxy.send_event(UserEvent::Tasks(out));
            Ok(())
        })));
    }
}

/// Mémoire privée d'un processus, en octets (0 si inconnue).
pub fn process_memory(pid: u32) -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return 0 };
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let ok = GetProcessMemoryInfo(
            h,
            &mut c as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if ok { c.PrivateUsage as u64 } else { 0 }
    }
}

/// Vidéo flottante : demande à la page de mettre sa vidéo en lecture dans une petite fenêtre.
/// Passe par le protocole DevTools avec `userGesture` : Chromium n'accepte l'image dans l'image
/// qu'après un geste de l'utilisateur, et ici c'est le clic sur un autre onglet (hors de la page).
pub fn auto_pip(view: &wry::WebView) {
    let wv = view.webview();
    let params = serde_json::json!({ "expression": "window.__rfAutoPip && window.__rfAutoPip()", "userGesture": true });
    unsafe {
        let _ = wv.CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Runtime.evaluate"),
            &windows_core::HSTRING::from(params.to_string()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
        );
    }
}

/// Miniature de l'onglet (JPEG d'environ 280 px de large), pour l'aperçu au survol.
pub fn thumbnail(view: &wry::WebView, tab: u32, width: f64, height: f64, proxy: EventLoopProxy<UserEvent>) {
    let wv = view.webview();
    // Pas de « clip » avec « scale » : WebView2 garde ce zoom et la page reste rétrécie dans un coin.
    let _ = (width, height);
    // « optimizeForSpeed » : encodage JPEG rapide (la capture ne ralentit pas la page affichée).
    let params = serde_json::json!({ "format": "jpeg", "quality": 35, "fromSurface": true, "captureBeyondViewport": false, "optimizeForSpeed": true });
    unsafe {
        let _ = wv.CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Page.captureScreenshot"),
            &windows_core::HSTRING::from(params.to_string()),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                if err.is_ok() {
                    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                    if let Some(data) = v["data"].as_str().filter(|d| d.len() > 200) {
                        let _ = proxy.send_event(UserEvent::Thumb(tab, format!("data:image/jpeg;base64,{data}")));
                    }
                }
                Ok(())
            })),
        );
    }
}

/// Retire la marque « Microsoft Edge WebView2 » des Client Hints (sec-ch-ua, navigator.userAgentData).
/// Google s'en sert pour refuser la connexion (« Ce navigateur n'est peut-être pas sécurisé »).
/// La chaîne User-Agent reste celle de WebView2 (identique à Edge) ; seule la liste des marques change.
pub fn hide_webview_brand(view: &wry::WebView) {
    let wv = view.webview();
    let wv2 = wv.clone();
    unsafe {
        let _ = wv.CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Browser.getVersion"),
            &windows_core::HSTRING::from("{}"),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |err, json| {
                if err.is_err() {
                    return Ok(());
                }
                let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
                let Some(ua) = v["userAgent"].as_str() else { return Ok(()) };
                let full = ua
                    .split("Chrome/")
                    .nth(1)
                    .and_then(|r| r.split_whitespace().next())
                    .unwrap_or("0.0.0.0")
                    .to_string();
                let edge = ua
                    .split("Edg/")
                    .nth(1)
                    .and_then(|r| r.split_whitespace().next())
                    .unwrap_or(&full)
                    .to_string();
                let major = |s: &str| s.split('.').next().unwrap_or("0").to_string();
                let params = serde_json::json!({
                    "userAgent": ua,
                    "userAgentMetadata": {
                        "brands": [
                            { "brand": "Microsoft Edge", "version": major(&edge) },
                            { "brand": "Chromium", "version": major(&full) },
                            { "brand": "Not_A Brand", "version": "24" }
                        ],
                        "fullVersionList": [
                            { "brand": "Microsoft Edge", "version": edge },
                            { "brand": "Chromium", "version": full },
                            { "brand": "Not_A Brand", "version": "24.0.0.0" }
                        ],
                        "platform": "Windows", "platformVersion": "15.0.0",
                        "architecture": "x86", "bitness": "64", "model": "",
                        "mobile": false, "wow64": false
                    }
                });
                let _ = wv2.CallDevToolsProtocolMethod(
                    &windows_core::HSTRING::from("Emulation.setUserAgentOverride"),
                    &windows_core::HSTRING::from(params.to_string()),
                    &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
                );
                Ok(())
            })),
        );
    }
}

/// Fuseau horaire vu par les pages (onglets « autre pays »).
pub fn set_timezone(view: &wry::WebView, tz: &str) {
    TOR_TIMEZONE.with(|t| *t.borrow_mut() = tz.to_string());
    let params = serde_json::json!({ "timezoneId": tz }).to_string();
    unsafe {
        let _ = view.webview().CallDevToolsProtocolMethod(
            &windows_core::HSTRING::from("Emulation.setTimezoneOverride"),
            &windows_core::HSTRING::from(params),
            &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
        );
    }
}

/// Petite fenêtre de message Windows (avant que l'interface de Lynxi existe).
pub fn alert(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let text = windows_core::HSTRING::from(text);
    unsafe {
        MessageBoxW(None, &text, w!("Lynxi"), MB_OK | MB_ICONINFORMATION);
    }
}

/// Menu du clic droit sur l'icône de Lynxi dans la barre des tâches (section « Tâches »), comme
/// Opera GX : Nouvel onglet, Nouvelle fenêtre, Nouvelle fenêtre privée. Chaque entrée relance
/// lynxi.exe avec un argument (`--new-tab`…) ; la copie déjà ouverte fait le travail.
/// Fait en arrière-plan : le Shell peut mettre un moment à répondre.
pub fn set_jump_list(lang: &str) {
    use crate::instance::Launch;
    let items: Vec<(String, &'static str)> = [
        ("Nouvel onglet", Launch::Tab),
        ("Nouvelle fenêtre", Launch::Window),
        ("Nouvelle fenêtre privée", Launch::Private),
    ]
    .into_iter()
    .map(|(fr, l)| (crate::i18n::tr(lang, fr, &[]), l.arg()))
    .collect();
    // Profil autre que celui de base : les entrées ouvrent ce profil.
    let profile = (crate::profiles::current() != crate::profiles::DEFAULT).then(|| format!(" --profile={}", crate::profiles::current()));
    std::thread::spawn(move || {
        static BUSY: Mutex<()> = Mutex::new(());
        let _busy = BUSY.lock();
        let Ok(exe) = std::env::current_exe() else { return };
        unsafe {
            use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let _ = (|| -> windows_core::Result<()> {
                use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
                use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
                use windows::Win32::System::Variant::VT_LPWSTR;
                use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
                use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
                use windows::Win32::UI::Shell::{DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW, SHStrDupW, ShellLink};
                use windows_core::HSTRING;
                let exe = HSTRING::from(exe.as_os_str());
                let list: ICustomDestinationList = CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
                let mut slots = 0u32;
                let _removed: IObjectArray = list.BeginList(&mut slots)?;
                let tasks: IObjectCollection = CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
                for (title, arg) in &items {
                    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                    link.SetPath(&exe)?;
                    link.SetArguments(&HSTRING::from(format!("{arg}{}", profile.as_deref().unwrap_or(""))))?;
                    link.SetIconLocation(&exe, 0)?;
                    link.SetDescription(&HSTRING::from(title.as_str()))?;
                    // Le texte affiché dans le menu est le titre du raccourci. Comme
                    // InitPropVariantFromString : texte alloué par COM, libéré par PropVariantClear.
                    let mut value = PROPVARIANT::default();
                    (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
                    (*value.Anonymous.Anonymous).Anonymous.pwszVal = SHStrDupW(&HSTRING::from(title.as_str()))?;
                    let store: IPropertyStore = link.cast()?;
                    let set = store.SetValue(&PKEY_Title, &value).and_then(|_| store.Commit());
                    let _ = PropVariantClear(&mut value);
                    set?;
                    tasks.AddObject(&link)?;
                }
                let tasks: IObjectArray = tasks.cast()?;
                list.AddUserTasks(&tasks)?;
                list.CommitList()
            })();
            if init {
                CoUninitialize();
            }
        }
    });
}

/// La fenêtre `hwnd` se voit-elle au point (x, y) de l'écran, sans autre fenêtre par-dessus ?
/// `skip` : la fenêtre qu'on est en train de déplacer (elle passe forcément au-dessus).
/// Évite de rattacher un onglet à une fenêtre cachée derrière une autre.
pub fn visible_at(hwnd: isize, skip: isize, x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindow, GetWindowLongPtrW, GetWindowRect, IsIconic, IsWindowVisible, GWL_EXSTYLE, GW_HWNDPREV, WS_EX_TRANSPARENT};
    // Fenêtre affichée (pas réduite, pas sur un autre bureau virtuel, pas « traversable » par la
    // souris comme certains calques d'écran) qui contient le point.
    let covers = |h: HWND| unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 {
            return false;
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4).is_ok() && cloaked != 0 {
            return false;
        }
        // Cadre visible (sans les bordures invisibles de redimensionnement de Windows 10/11).
        let mut r = RECT::default();
        let ok = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, std::mem::size_of::<RECT>() as u32).is_ok()
            || GetWindowRect(h, &mut r).is_ok();
        ok && x >= r.left && x < r.right && y >= r.top && y < r.bottom
    };
    let target = HWND(hwnd as _);
    if !covers(target) {
        return false;
    }
    // Fenêtres au-dessus d'elle, de la plus proche à la plus haute.
    let mut above = unsafe { GetWindow(target, GW_HWNDPREV) };
    for _ in 0..4000 {
        let Ok(h) = above else { break };
        if h.is_invalid() {
            break;
        }
        if h.0 as isize != skip && covers(h) {
            return false;
        }
        above = unsafe { GetWindow(h, GW_HWNDPREV) };
    }
    true
}

/// Autorise la copie déjà ouverte de Lynxi à passer au premier plan (elle reçoit nos liens).
pub fn allow_foreground() {
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
}

/// Case cochée ou non dans l'installateur (None : la question n'a pas été posée).
pub fn setup_choice(name: windows_core::PCWSTR) -> Option<bool> {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut v = 0u32;
    let mut size = 4u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Lynxi"), name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as *mut _), Some(&mut size)) };
    r.is_ok().then_some(v != 0)
}

/// Lynxi est-il le navigateur par défaut (liens https) ?
pub fn is_default_browser() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https\\UserChoice"),
            w!("ProgId"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return false;
    }
    let len = (size as usize / 2).saturating_sub(1).min(buf.len());
    String::from_utf16_lossy(&buf[..len]) == "LynxiURL"
}

/// Ouvre la page de Windows où l'on choisit Lynxi comme navigateur par défaut.
pub fn open_default_apps() {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    unsafe {
        ShellExecuteW(None, w!("open"), w!("ms-settings:defaultapps?registeredAppUser=Lynxi"), None, None, SW_SHOWNORMAL);
    }
}

/// Efface les cookies des sites qui ne sont pas dans `keep` (domaines principaux), et les autres
/// données (stockage local, IndexedDB, cache des scripts…) des `origins` indiquées.
pub fn sweep_site_data(view: &wry::WebView, keep: std::collections::HashSet<String>, origins: Vec<String>) {
    let wv = view.webview();
    unsafe {
        if let Ok(mgr) = wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) {
            let mgr2 = mgr.clone();
            let _ = mgr.GetCookies(
                w!(""),
                &GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                    let Some(list) = list else { return Ok(()) };
                    let mut n = 0u32;
                    let _ = list.Count(&mut n);
                    for i in 0..n {
                        if let Ok(c) = list.GetValueAtIndex(i) {
                            let domain = pwstr(|p| c.Domain(p)).trim_start_matches('.').to_ascii_lowercase();
                            if !keep.contains(crate::adblock::base_domain(&domain)) {
                                let _ = mgr2.DeleteCookie(&c);
                            }
                        }
                    }
                    Ok(())
                })),
            );
        }
        for origin in origins {
            let params = serde_json::json!({
                "origin": origin,
                "storageTypes": "file_systems,indexeddb,local_storage,shader_cache,websql,service_workers,cache_storage"
            });
            let _ = wv.CallDevToolsProtocolMethod(
                &windows_core::HSTRING::from("Storage.clearDataForOrigin"),
                &windows_core::HSTRING::from(params.to_string()),
                &CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(()))),
            );
        }
    }
}

/// Ajoute des cookies importés d'un autre navigateur au profil principal (celui de la barre
/// d'outils : jamais les fenêtres privées ni les conteneurs). Renvoie (ajoutés, refusés).
pub fn add_cookies(view: &wry::WebView, list: &[crate::cookies::Cookie]) -> (usize, usize) {
    use windows_core::HSTRING;
    let wv = view.webview();
    let Ok(mgr) = (unsafe { wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) }) else {
        return (0, list.len());
    };
    let (mut added, mut failed) = (0, 0);
    for c in list {
        let res: windows_core::Result<()> = unsafe {
            (|| {
                let ck = mgr.CreateCookie(&HSTRING::from(c.name.as_str()), &HSTRING::from(c.value.as_str()), &HSTRING::from(c.domain.as_str()), &HSTRING::from(c.path.as_str()))?;
                // -1 : cookie de session (effacé à la fermeture de Lynxi).
                ck.SetExpires(c.expires.unwrap_or(-1.0))?;
                ck.SetIsSecure(c.secure)?;
                ck.SetIsHttpOnly(c.http_only)?;
                ck.SetSameSite(match c.same_site {
                    0 => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_NONE,
                    2 => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_STRICT,
                    _ => COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX,
                })?;
                mgr.AddOrUpdateCookie(&ck)
            })()
        };
        if res.is_ok() {
            added += 1;
        } else {
            failed += 1;
        }
    }
    (added, failed)
}
