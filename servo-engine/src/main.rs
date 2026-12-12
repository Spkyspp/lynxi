// RustFox — moteur Servo (expérimental).
// Servo est le moteur web écrit en Rust, créé à l'origine par Mozilla.
// La fenêtre contient une barre d'outils (une page Servo) et un onglet Servo par page ouverte.
// Chaque page est dessinée hors écran, puis copiée au bon endroit dans la fenêtre.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[path = "../../src/adblock.rs"]
mod adblock;
#[path = "../../src/i18n.rs"]
mod i18n;
mod keyutils;
#[path = "../../src/store.rs"]
mod store;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use euclid::{Point2D, Rect, Scale, Size2D};
use servo::{
    ConsoleLogLevel, CreateNewWebViewRequest, Cursor, DevicePoint, EventLoopWaker, InputEvent, LoadStatus,
    MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent, OffscreenRenderingContext,
    RenderingContext, Servo, ServoBuilder, WebResourceLoad, WebResourceResponse, WebView, WebViewBuilder,
    WebViewDelegate, WebViewPoint, WheelDelta, WheelEvent, WheelMode, WindowRenderingContext,
};
use store::Store;
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{CursorIcon, Icon, Window, WindowId};

/// Hauteur de la barre d'outils, en pixels logiques.
const TOOLBAR_H: f64 = 82.0;

/// Mêmes moteurs de recherche que la version WebView2 (et que Firefox).
const ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?client=firefox-b-d&q="),
    ("bing", "Bing", "https://www.bing.com/search?form=MOZLBR&pc=MOZI&q="),
    ("ddg", "DuckDuckGo", "https://duckduckgo.com/?t=ffab&q="),
    ("qwant", "Qwant", "https://www.qwant.com/?client=brz-moz&t=web&q="),
    ("wiki", "Wikipédia (fr)", "https://fr.wikipedia.org/wiki/Sp%C3%A9cial:Recherche?search="),
];

fn main() {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("impossible d'initialiser le chiffrement");
    let event_loop = EventLoop::<Wake>::with_user_event().build().expect("boucle d'événements");
    let mut app = App { waker: Waker(event_loop.create_proxy()), state: None };
    let _ = event_loop.run_app(&mut app);
}

// ---------- Réveil de la boucle d'événements par Servo ----------

#[derive(Debug)]
struct Wake;

#[derive(Clone)]
struct Waker(EventLoopProxy<Wake>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        let _ = self.0.send_event(Wake);
    }
}

// ---------- État ----------

struct Tab {
    webview: WebView,
    ctx: Rc<OffscreenRenderingContext>,
    title: String,
    url: String,
    loading: bool,
}

/// Commandes à exécuter après le tour de Servo (pour ne jamais modifier l'état pendant un rappel).
enum Cmd {
    Toolbar(String),
    NewTab(Option<String>),
    Adopt(CreateNewWebViewRequest),
    Sync,
}

struct State {
    window: Window,
    servo: Servo,
    window_ctx: Rc<WindowRenderingContext>,
    toolbar: RefCell<Option<(WebView, Rc<OffscreenRenderingContext>)>>,
    tabs: RefCell<Vec<Tab>>,
    active: Cell<usize>,
    pending: RefCell<Vec<Cmd>>,
    cursor: Cell<PhysicalPosition<f64>>,
    modifiers: Cell<ModifiersState>,
    toolbar_focused: Cell<bool>,
    store: RefCell<Store>,
    closed: RefCell<Vec<String>>,
}

struct App {
    waker: Waker,
    state: Option<Rc<State>>,
}

fn data_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join(if cfg!(windows) { "RustFox" } else { "rustfox" })
}

impl State {
    fn scale(&self) -> f64 {
        self.window.scale_factor()
    }
    fn toolbar_px(&self) -> u32 {
        (TOOLBAR_H * self.scale()).round() as u32
    }
    fn toolbar_size(&self) -> PhysicalSize<u32> {
        let s = self.window.inner_size();
        PhysicalSize::new(s.width.max(1), self.toolbar_px())
    }
    fn content_size(&self) -> PhysicalSize<u32> {
        let s = self.window.inner_size();
        PhysicalSize::new(s.width.max(1), s.height.saturating_sub(self.toolbar_px()).max(1))
    }

    fn lang(&self) -> String {
        i18n::resolve(&self.store.borrow().settings.language)
    }

    fn engine(&self) -> (&'static str, &'static str, &'static str) {
        let id = self.store.borrow().settings.engine.clone();
        *ENGINES.iter().find(|e| e.0 == id).unwrap_or(&ENGINES[0])
    }

    fn active_webview(&self) -> Option<WebView> {
        self.tabs.borrow().get(self.active.get()).map(|t| t.webview.clone())
    }

    fn tab_index(&self, webview: &WebView) -> Option<usize> {
        self.tabs.borrow().iter().position(|t| t.webview.id() == webview.id())
    }

    fn is_toolbar(&self, webview: &WebView) -> bool {
        self.toolbar.borrow().as_ref().map(|(t, _)| t.id() == webview.id()).unwrap_or(false)
    }

    fn create_toolbar(self: &Rc<Self>) {
        let ctx = Rc::new(self.window_ctx.offscreen_context(self.toolbar_size()));
        let html = include_str!("toolbar.html").replace("{{I18N}}", &i18n::script(&self.lang()));
        let url = Url::parse(&format!("data:text/html;base64,{}", base64(html.as_bytes()))).unwrap();
        let webview = WebViewBuilder::new(&self.servo, ctx.clone() as Rc<dyn RenderingContext>)
            .url(url)
            .hidpi_scale_factor(Scale::new(self.scale() as f32))
            .delegate(self.clone())
            .build();
        *self.toolbar.borrow_mut() = Some((webview, ctx));
    }

    fn add_tab(self: &Rc<Self>, url: Option<String>, request: Option<CreateNewWebViewRequest>) {
        let blank = url.is_none() && request.is_none();
        let ctx = Rc::new(self.window_ctx.offscreen_context(self.content_size()));
        let rc = ctx.clone() as Rc<dyn RenderingContext>;
        let builder = match request {
            Some(req) => req.builder(rc),
            None => {
                let target = url.unwrap_or_else(|| self.newtab_url());
                let url = Url::parse(&target).unwrap_or_else(|_| Url::parse(&self.newtab_url()).unwrap());
                WebViewBuilder::new(&self.servo, rc).url(url)
            }
        };
        let webview = builder
            .hidpi_scale_factor(Scale::new(self.scale() as f32))
            .delegate(self.clone())
            .build();
        let i = (self.active.get() + 1).min(self.tabs.borrow().len());
        self.tabs.borrow_mut().insert(
            i,
            Tab { webview, ctx, title: String::new(), url: String::new(), loading: true },
        );
        self.select(i);
        self.focus_toolbar(blank);
    }

    fn select(&self, i: usize) {
        let tabs = self.tabs.borrow();
        if i >= tabs.len() {
            return;
        }
        for (j, t) in tabs.iter().enumerate() {
            if j == i {
                t.webview.show();
            } else {
                t.webview.hide();
            }
        }
        self.active.set(i);
        drop(tabs);
        self.update_title();
        self.sync();
        self.window.request_redraw();
    }

    /// Ferme un onglet. Renvoie true s'il n'en reste plus.
    fn close_tab(&self, i: usize) -> bool {
        let mut tabs = self.tabs.borrow_mut();
        if i >= tabs.len() {
            return false;
        }
        let tab = tabs.remove(i);
        if tab.url.starts_with("http") {
            self.closed.borrow_mut().push(tab.url.clone());
        }
        let left = tabs.len();
        drop(tabs);
        if left == 0 {
            return true;
        }
        let a = self.active.get();
        self.select(if a > i || a >= left { a.saturating_sub(1).min(left - 1) } else { a });
        false
    }

    fn focus_toolbar(&self, on: bool) {
        self.toolbar_focused.set(on);
        if let Some((t, _)) = self.toolbar.borrow().as_ref() {
            t.set_focused(on);
            t.evaluate_javascript(if on { "focusUrl()" } else { "window.blurUrl && blurUrl()" }, |_| {});
        }
        if let Some(w) = self.active_webview() {
            w.set_focused(!on);
        }
    }

    fn update_title(&self) {
        let title = self.tabs.borrow().get(self.active.get()).map(|t| t.title.clone()).unwrap_or_default();
        let t = if title.trim().is_empty() { "RustFox (Servo)".into() } else { format!("{title} — RustFox (Servo)") };
        self.window.set_title(&t);
    }

    /// Envoie l'état des onglets à la barre d'outils.
    fn sync(&self) {
        let tabs = self.tabs.borrow();
        let list: Vec<_> = tabs
            .iter()
            .map(|t| {
                let title = if !t.title.trim().is_empty() {
                    t.title.clone()
                } else if t.url.is_empty() || t.url.starts_with("data:") {
                    "Nouvel onglet".into()
                } else {
                    t.url.clone()
                };
                serde_json::json!({ "title": title, "loading": t.loading })
            })
            .collect();
        let cur = tabs.get(self.active.get());
        let url = cur.map(|t| if t.url.starts_with("data:") { String::new() } else { t.url.clone() }).unwrap_or_default();
        let store = self.store.borrow();
        let state = serde_json::json!({
            "tabs": list,
            "active": self.active.get(),
            "url": url,
            "loading": cur.map(|t| t.loading).unwrap_or(false),
            "star": url.starts_with("http") && store.is_bookmarked(&url),
            "engine": self.engine().1,
        });
        if let Some((t, _)) = self.toolbar.borrow().as_ref() {
            t.evaluate_javascript(format!("window.render && render({state})"), |_| {});
        }
    }

    fn newtab_url(&self) -> String {
        let (_, name, search) = self.engine();
        let tiles: String = self
            .store
            .borrow()
            .bookmarks
            .iter()
            .take(12)
            .map(|b| {
                let host = adblock::host_of(&b.url);
                let letter = host.trim_start_matches("www.").chars().next().unwrap_or('?').to_uppercase().to_string();
                format!(r#"<a class="tile" href="{}"><div class="ic">{}</div><div class="nm">{}</div></a>"#,
                    html_escape(&b.url), html_escape(&letter), html_escape(&b.title))
            })
            .collect();
        let html = include_str!("newtab.html")
            .replace("{{I18N}}", &i18n::script(&self.lang()))
            .replace("{{ENGINE}}", name)
            .replace("{{SEARCH}}", search)
            .replace("{{TILES}}", &tiles);
        format!("data:text/html;base64,{}", base64(html.as_bytes()))
    }

    fn navigate(&self, input: &str) {
        let target = resolve_input(input, self.engine().2);
        if target.is_empty() {
            return;
        }
        if let (Some(w), Ok(url)) = (self.active_webview(), Url::parse(&target)) {
            w.load(url);
        }
        self.focus_toolbar(false);
    }

    /// Commandes de la barre d'outils et des raccourcis clavier. Renvoie true pour quitter.
    fn command(self: &Rc<Self>, cmd: &str, event_loop: &ActiveEventLoop) {
        debug(&format!("cmd: {cmd}"));
        let (name, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        let w = self.active_webview();
        match name {
            "ready" => self.sync(),
            "new" => self.add_tab(None, None),
            "select" => self.select(arg.parse().unwrap_or(0)),
            "close" => {
                let i = arg.parse().unwrap_or(self.active.get());
                if self.close_tab(i) {
                    event_loop.exit();
                }
            }
            "nexttab" | "prevtab" => {
                let n = self.tabs.borrow().len();
                if n > 0 {
                    let a = self.active.get();
                    self.select(if name == "nexttab" { (a + 1) % n } else { (a + n - 1) % n });
                }
            }
            "reopen" => {
                if let Some(u) = self.closed.borrow_mut().pop() {
                    self.pending.borrow_mut().push(Cmd::NewTab(Some(u)));
                }
            }
            "back" => { if let Some(w) = w { w.go_back(1); } }
            "forward" => { if let Some(w) = w { w.go_forward(1); } }
            "reload" => { if let Some(w) = w { w.reload(); } }
            "home" => {
                if let (Some(w), Ok(u)) = (w, Url::parse(&self.newtab_url())) {
                    w.load(u);
                }
            }
            "go" => self.navigate(arg),
            "focusurl" => self.focus_toolbar(true),
            "blururl" => self.focus_toolbar(false),
            "star" => {
                let (url, title) = self
                    .tabs
                    .borrow()
                    .get(self.active.get())
                    .map(|t| (t.url.clone(), t.title.clone()))
                    .unwrap_or_default();
                if url.starts_with("http") {
                    self.store.borrow_mut().toggle_bookmark(&url, &title, "");
                    self.sync();
                }
            }
            "webview2" => {
                // Retour au moteur WebView2 : on l'enregistre et on relance RustFox.
                {
                    let mut st = self.store.borrow_mut();
                    st.settings.engine_kind = "webview2".into();
                    st.save_settings();
                }
                if let Ok(exe) = std::env::current_exe() {
                    let main = exe.with_file_name(if cfg!(windows) { "rustfox.exe" } else { "rustfox" });
                    let _ = std::process::Command::new(main).spawn();
                }
                event_loop.exit();
            }
            _ => {}
        }
    }

    fn handle_pending(self: &Rc<Self>, event_loop: &ActiveEventLoop) {
        loop {
            let cmds: Vec<Cmd> = std::mem::take(&mut *self.pending.borrow_mut());
            if cmds.is_empty() {
                break;
            }
            for c in cmds {
                match c {
                    Cmd::Toolbar(m) => self.command(&m, event_loop),
                    Cmd::NewTab(u) => self.add_tab(u, None),
                    Cmd::Adopt(req) => self.add_tab(None, Some(req)),
                    Cmd::Sync => self.sync(),
                }
            }
        }
    }

    fn resize(&self) {
        if let Some((t, ctx)) = self.toolbar.borrow().as_ref() {
            ctx.resize(self.toolbar_size());
            t.resize(self.toolbar_size());
        }
        for tab in self.tabs.borrow().iter() {
            tab.ctx.resize(self.content_size());
            tab.webview.resize(self.content_size());
        }
        self.window.request_redraw();
    }

    /// Dessine la barre et l'onglet actif dans la fenêtre.
    fn paint(&self) {
        let toolbar = self.toolbar.borrow();
        let tabs = self.tabs.borrow();
        let active = tabs.get(self.active.get());
        if let Some((t, _)) = toolbar.as_ref() {
            t.paint();
        }
        if let Some(tab) = active {
            tab.webview.paint();
        }
        let _ = self.window_ctx.make_current();
        self.window_ctx.prepare_for_rendering();
        let gl = self.window_ctx.glow_gl_api();
        let size = self.window.inner_size();
        let (w, h, tb) = (size.width as i32, size.height as i32, self.toolbar_px() as i32);
        // OpenGL compte les lignes depuis le bas de la fenêtre.
        if let Some(cb) = toolbar.as_ref().and_then(|(_, c)| c.render_to_parent_callback()) {
            cb(&gl, Rect::new(Point2D::new(0, h - tb), Size2D::new(w, tb)));
        }
        if let Some(cb) = active.and_then(|t| t.ctx.render_to_parent_callback()) {
            cb(&gl, Rect::new(Point2D::new(0, 0), Size2D::new(w, (h - tb).max(1))));
        }
        self.window_ctx.present();
    }

    /// Envoie un événement souris à la barre ou à la page, selon où se trouve le pointeur.
    fn mouse_target(&self) -> Option<(WebView, DevicePoint)> {
        let p = self.cursor.get();
        let tb = self.toolbar_px() as f64;
        if p.y < tb {
            self.toolbar.borrow().as_ref().map(|(t, _)| (t.clone(), DevicePoint::new(p.x as f32, p.y as f32)))
        } else {
            self.active_webview().map(|w| (w, DevicePoint::new(p.x as f32, (p.y - tb) as f32)))
        }
    }

    /// Raccourcis clavier gérés par RustFox. Renvoie la commande si la touche en est un.
    fn shortcut(&self, key: &Key, mods: ModifiersState) -> Option<&'static str> {
        let ctrl = mods.control_key() || mods.super_key();
        match key {
            Key::Named(NamedKey::F5) => Some("reload"),
            Key::Named(NamedKey::Tab) if ctrl => Some(if mods.shift_key() { "prevtab" } else { "nexttab" }),
            Key::Named(NamedKey::ArrowLeft) if mods.alt_key() => Some("back"),
            Key::Named(NamedKey::ArrowRight) if mods.alt_key() => Some("forward"),
            Key::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "t" if mods.shift_key() => Some("reopen"),
                "t" => Some("new"),
                "w" => Some("close"),
                "l" => Some("focusurl"),
                "r" => Some("reload"),
                "d" => Some("star"),
                _ => None,
            },
            _ => None,
        }
    }
}

// ---------- Rappels de Servo ----------

impl WebViewDelegate for State {
    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }

    fn notify_url_changed(&self, webview: WebView, url: Url) {
        if let Some(i) = self.tab_index(&webview) {
            self.tabs.borrow_mut()[i].url = url.to_string();
            self.pending.borrow_mut().push(Cmd::Sync);
        }
    }

    fn notify_page_title_changed(&self, webview: WebView, title: Option<String>) {
        if let Some(i) = self.tab_index(&webview) {
            let title = title.unwrap_or_default();
            let url = {
                let mut tabs = self.tabs.borrow_mut();
                tabs[i].title = title.clone();
                tabs[i].url.clone()
            };
            if url.starts_with("http") && !title.is_empty() {
                self.store.borrow_mut().set_visit_title(&url, &title);
            }
            if i == self.active.get() {
                self.update_title();
            }
            self.pending.borrow_mut().push(Cmd::Sync);
        }
    }

    fn notify_load_status_changed(&self, webview: WebView, status: LoadStatus) {
        if let Some(i) = self.tab_index(&webview) {
            let done = matches!(status, LoadStatus::Complete | LoadStatus::Stopped);
            let (url, title) = {
                let mut tabs = self.tabs.borrow_mut();
                tabs[i].loading = !done;
                (tabs[i].url.clone(), tabs[i].title.clone())
            };
            if matches!(status, LoadStatus::Complete) && url.starts_with("http") {
                self.store.borrow_mut().add_visit(&url, &title);
            }
            self.pending.borrow_mut().push(Cmd::Sync);
        }
    }

    fn notify_cursor_changed(&self, _: WebView, cursor: Cursor) {
        let icon = match cursor {
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Text | Cursor::VerticalText => CursorIcon::Text,
            Cursor::Wait => CursorIcon::Wait,
            Cursor::Progress => CursorIcon::Progress,
            Cursor::Crosshair => CursorIcon::Crosshair,
            Cursor::Move | Cursor::AllScroll => CursorIcon::Move,
            Cursor::Grab => CursorIcon::Grab,
            Cursor::Grabbing => CursorIcon::Grabbing,
            Cursor::NotAllowed | Cursor::NoDrop => CursorIcon::NotAllowed,
            Cursor::EwResize | Cursor::EResize | Cursor::WResize | Cursor::ColResize => CursorIcon::EwResize,
            Cursor::NsResize | Cursor::NResize | Cursor::SResize | Cursor::RowResize => CursorIcon::NsResize,
            _ => CursorIcon::Default,
        };
        self.window.set_cursor(icon);
    }

    fn show_console_message(&self, webview: WebView, _level: ConsoleLogLevel, message: String) {
        // La barre d'outils parle à RustFox par des messages de console « RFCMD: ».
        if self.is_toolbar(&webview) {
            if let Some(cmd) = message.strip_prefix("RFCMD:") {
                self.pending.borrow_mut().push(Cmd::Toolbar(cmd.to_string()));
                // Servo n'appelle pas toujours un réveil après un message de console.
                self.window.request_redraw();
            }
        }
    }

    fn request_create_new(&self, _parent: WebView, request: CreateNewWebViewRequest) {
        self.pending.borrow_mut().push(Cmd::Adopt(request));
    }

    fn load_web_resource(&self, webview: WebView, load: WebResourceLoad) {
        // Bloqueur de pubs : même liste que la version WebView2.
        let req = load.request();
        if req.is_for_main_frame || self.is_toolbar(&webview) {
            return;
        }
        let url = req.url.clone().into_url();
        let host = adblock::host_of(url.as_str());
        let top = self.tab_index(&webview).map(|i| self.tabs.borrow()[i].url.clone()).unwrap_or_default();
        let top_host = adblock::host_of(&top);
        if adblock::same_site(&host, &top_host) || !adblock::is_blocked(&host) {
            return;
        }
        if self.store.borrow().adblock_on(&top_host) {
            load.intercept(WebResourceResponse::new(url)).cancel();
        }
    }
}

// ---------- Boucle d'événements ----------

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let icon = Icon::from_rgba(include_bytes!("../../assets/icon64.rgba").to_vec(), 64, 64).ok();
        let window = event_loop
            .create_window(
                Window::default_attributes()
                    .with_title("RustFox (Servo)")
                    .with_inner_size(LogicalSize::new(1280.0, 820.0))
                    .with_min_inner_size(LogicalSize::new(520.0, 320.0))
                    .with_window_icon(icon),
            )
            .expect("impossible de créer la fenêtre");
        let display = event_loop.display_handle().expect("écran");
        let handle = window.window_handle().expect("fenêtre");
        let window_ctx = Rc::new(
            WindowRenderingContext::new(display, handle, window.inner_size()).expect("contexte OpenGL"),
        );
        let _ = window_ctx.make_current();

        let servo = ServoBuilder::default().event_loop_waker(Box::new(self.waker.clone())).build();

        let dir = data_dir().join("profil");
        let _ = std::fs::create_dir_all(&dir);
        let state = Rc::new(State {
            window,
            servo,
            window_ctx,
            toolbar: RefCell::new(None),
            tabs: RefCell::new(Vec::new()),
            active: Cell::new(0),
            pending: RefCell::new(Vec::new()),
            cursor: Cell::new(PhysicalPosition::new(0.0, 0.0)),
            modifiers: Cell::new(ModifiersState::empty()),
            toolbar_focused: Cell::new(false),
            store: RefCell::new(Store::open(dir)),
            closed: RefCell::new(Vec::new()),
        });
        state.create_toolbar();
        // Une adresse passée en argument (« rustfox-servo https://… ») s'ouvre directement.
        let start = std::env::args().nth(1).filter(|a| a.starts_with("http"));
        state.add_tab(start, None);
        self.state = Some(state);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: Wake) {
        if let Some(s) = self.state.clone() {
            s.servo.spin_event_loop();
            s.handle_pending(event_loop);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(s) = self.state.clone() else { return };
        s.servo.spin_event_loop();
        s.handle_pending(event_loop);

        match event {
            WindowEvent::CloseRequested => {
                s.store.borrow().save_history();
                event_loop.exit();
            }
            WindowEvent::RedrawRequested => s.paint(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => s.resize(),
            WindowEvent::ModifiersChanged(m) => s.modifiers.set(m.state()),
            WindowEvent::CursorMoved { position, .. } => {
                s.cursor.set(position);
                if let Some((w, p)) = s.mouse_target() {
                    w.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(WebViewPoint::Device(p))));
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    winit::event::MouseButton::Left => MouseButton::Primary,
                    winit::event::MouseButton::Right => MouseButton::Secondary,
                    winit::event::MouseButton::Middle => MouseButton::Auxiliary,
                    winit::event::MouseButton::Back => MouseButton::Back,
                    winit::event::MouseButton::Forward => MouseButton::Forward,
                    winit::event::MouseButton::Other(n) => MouseButton::Other(n),
                };
                // Boutons « précédent / suivant » de la souris.
                if state == ElementState::Pressed {
                    match button {
                        MouseButton::Back => return s.command("back", event_loop),
                        MouseButton::Forward => return s.command("forward", event_loop),
                        _ => {}
                    }
                }
                let action = if state == ElementState::Pressed { MouseButtonAction::Down } else { MouseButtonAction::Up };
                if let Some((w, p)) = s.mouse_target() {
                    if state == ElementState::Pressed {
                        let on_toolbar = s.is_toolbar(&w);
                        s.toolbar_focused.set(on_toolbar);
                        w.set_focused(true);
                        if !on_toolbar {
                            if let Some((t, _)) = s.toolbar.borrow().as_ref() {
                                t.set_focused(false);
                                t.evaluate_javascript("window.blurUrl && blurUrl()", |_| {});
                            }
                        }
                    }
                    w.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                        action,
                        button,
                        WebViewPoint::Device(p),
                    )));
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy, mode) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => ((x * 76.0) as f64, (y * 76.0) as f64, WheelMode::DeltaPixel),
                    MouseScrollDelta::PixelDelta(d) => (d.x, d.y, WheelMode::DeltaPixel),
                };
                if let Some((w, p)) = s.mouse_target() {
                    let mods = keyutils_modifiers(s.modifiers.get());
                    w.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                        WheelDelta { x: dx, y: dy, z: 0.0, mode },
                        WebViewPoint::Device(p),
                        mods,
                    )));
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                debug(&format!("key: {:?} toolbar={}", event.logical_key, s.toolbar_focused.get()));
                if event.state == ElementState::Pressed {
                    if let Some(cmd) = s.shortcut(&event.logical_key, s.modifiers.get()) {
                        s.command(cmd, event_loop);
                        s.handle_pending(event_loop);
                        return;
                    }
                }
                let target = if s.toolbar_focused.get() {
                    s.toolbar.borrow().as_ref().map(|(t, _)| t.clone())
                } else {
                    s.active_webview()
                };
                if let Some(w) = target {
                    let ev = keyutils::keyboard_event_from_winit(&event, s.modifiers.get());
                    w.notify_input_event(InputEvent::Keyboard(ev));
                }
            }
            _ => {}
        }
        s.handle_pending(event_loop);
    }
}

fn debug(msg: &str) {
    if std::env::var_os("RUSTFOX_DEBUG").is_some() {
        eprintln!("{msg}");
    }
}

fn keyutils_modifiers(m: ModifiersState) -> keyboard_types::Modifiers {
    let mut out = keyboard_types::Modifiers::empty();
    if m.shift_key() { out |= keyboard_types::Modifiers::SHIFT; }
    if m.control_key() { out |= keyboard_types::Modifiers::CONTROL; }
    if m.alt_key() { out |= keyboard_types::Modifiers::ALT; }
    if m.super_key() { out |= keyboard_types::Modifiers::META; }
    out
}

// ---------- Utilitaires ----------

/// Comme dans Firefox : une adresse est ouverte, tout le reste est recherché.
fn resolve_input(input: &str, search_url: &str) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    let lower = s.to_ascii_lowercase();
    if ["http://", "https://", "file://", "about:", "data:"].iter().any(|p| lower.starts_with(p)) {
        return s.to_string();
    }
    let host = s.split(['/', '?', '#']).next().unwrap_or("");
    let looks_like_host = !s.contains(char::is_whitespace)
        && (host.starts_with("localhost") || (host.contains('.') && !host.starts_with('.') && !host.ends_with('.')));
    if looks_like_host {
        let scheme = if host.starts_with("localhost") || host.starts_with("127.") { "http" } else { "https" };
        format!("{scheme}://{s}")
    } else {
        let mut q = String::new();
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => q.push(b as char),
                b' ' => q.push('+'),
                _ => q.push_str(&format!("%{b:02X}")),
            }
        }
        format!("{search_url}{q}")
    }
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64() {
        assert_eq!(super::base64(b"Rust"), "UnVzdA==");
        assert_eq!(super::base64(b"Fox"), "Rm94");
    }
}
