// Lynxi — navigateur web léger en Rust.
// Une barre d'outils (onglets + adresse) et une "webview" par onglet, dans une même fenêtre.
// Les recherches utilisent les mêmes moteurs (et les mêmes URL) que Firefox.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accel;
mod adblock;
mod cleanurl;
mod crash;
mod errors;
mod extensions;
mod filters;
mod fts;
mod i18n;
mod cookies;
mod importer;
mod instance;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(windows))]
mod native;
mod pages;
mod passwords;
mod pdfviewer;
mod pwcheck;
mod profiles;
#[cfg(not(windows))]
mod rules;
#[cfg(not(windows))]
mod secrets;
mod store;
mod suggest;
mod sync;
mod theme;
mod threats;
mod totp;
mod tor;
mod update;
mod video;
#[cfg(windows)]
mod win;

use pages::{display_url, internal_page, internal_url};
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use passwords::{origin_of, Vault};
use store::{Session, SessionTab, Store};
use tao::{
    dpi::{LogicalPosition, LogicalSize},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{CursorIcon, Fullscreen, Icon, ResizeDirection, Window, WindowBuilder},
};
use wry::{PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

const TABS_H: f64 = 38.0;
const NAV_H: f64 = 44.0;
const FIND_H: f64 = 40.0;
const BAR_H: f64 = 30.0;
const INFO_H: f64 = 40.0;
const MENU_W: f64 = 290.0;
/// Largeur de la colonne des onglets verticaux.
const SIDEBAR_W: f64 = 250.0;
/// Largeur de la barre du panneau latéral (à droite).
const STRIP_W: f64 = 46.0;
/// Identifiant réservé aux vues du panneau latéral (ajouté à l'identifiant du site).
const PANEL_BASE: u32 = 1_000_000;
/// Numéro du moteur WebView2 en cours : augmente à chaque fois que Lynxi doit le relancer.
static ENGINE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Numéros des petites fenêtres ouvertes par les sites (voir win::popup).
#[cfg_attr(not(windows), allow(dead_code))]
pub const POPUP_BASE: u32 = 2_000_000_000;
/// Panneau latéral : numéro réservé au bloc-notes (0 est la liste de lecture).
const NOTES_PANEL: u32 = 999_999;
/// Essais en https:// d'une même adresse http:// avant de conclure que le site ne fonctionne qu'en HTTP.
const MAX_UPGRADES: u8 = 2;
/// Bordure invisible qui permet de redimensionner la fenêtre (sans cadre Windows).
const BORDER: f64 = 4.0;
/// Intervalle minimal entre deux envois d'état à la barre d'outils.
const SYNC_INTERVAL: Duration = Duration::from_millis(25);
/// Intervalle minimal entre deux enregistrements de la session et de l'historique.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);
/// Couleurs des groupes d'onglets (comme Chrome).
pub const GROUP_COLORS: &[(&str, &str)] = &[
    ("grey", "#8e8c86"), ("blue", "#4d8ff7"), ("red", "#ee5a52"), ("yellow", "#f5b400"), ("green", "#3fb56b"),
    ("pink", "#f06ba8"), ("purple", "#a77bf3"), ("cyan", "#2bb8c9"), ("orange", "#f58a3b"),
];
const ZOOM_STEPS: &[f64] = &[0.3, 0.5, 0.67, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// Moteurs de recherche intégrés à Firefox (version française),
/// avec les mêmes paramètres d'URL que ceux utilisés par Firefox.
pub struct Engine {
    pub id: &'static str,
    pub name: &'static str,
    pub search_url: &'static str, // le texte recherché est ajouté à la fin
}

pub const ENGINES: &[Engine] = &[
    Engine { id: "google", name: "Google", search_url: "https://www.google.com/search?client=firefox-b-d&q=" },
    Engine { id: "bing", name: "Bing", search_url: "https://www.bing.com/search?form=MOZLBR&pc=MOZI&q=" },
    Engine { id: "ddg", name: "DuckDuckGo", search_url: "https://duckduckgo.com/?t=ffab&q=" },
    Engine { id: "qwant", name: "Qwant", search_url: "https://www.qwant.com/?client=brz-moz&t=web&q=" },
];

/// Raccourcis clavier, injectés dans chaque page et dans la barre d'outils.
const KEYS_JS: &str = r#"(() => {
  "use strict";
  if (window.top !== window || window.__rfKeys) return; window.__rfKeys = 1;
  // Lu avant les scripts de la page : elle ne peut pas le remplacer pour lire ce qui est envoyé.
  const wv = window.chrome && window.chrome.webview;
  const post = wv && wv.postMessage ? wv.postMessage.bind(wv) : window.ipc.postMessage.bind(window.ipc);
  // Secret gardé dans cette fermeture : une page ne peut pas envoyer un raccourci à la place du clavier.
  const K = "__PAGEKEY__", MAP = __KEYMAP__;
  const send = (c) => post("key:" + K + c);
  // Page des paramètres de Lynxi pendant le choix d'un raccourci (jamais un site).
  const internal = location.protocol === "lynxi:" || location.hostname === "lynxi.localhost";
  const capturing = () => internal && window.__rfCapture;
  addEventListener("keydown", (e) => {
    if (!e.isTrusted || !e.key || capturing()) return;
    const k = e.key.toLowerCase(), ctrl = e.ctrlKey || e.metaKey;
    // Raccourcis personnalisés (Paramètres → Raccourcis clavier).
    {
      const code = e.code || "";
      const key = code.startsWith("Key") ? code.slice(3).toLowerCase() : code.startsWith("Digit") ? code.slice(5) : k;
      const combo = [ctrl && "ctrl", e.altKey && "alt", e.shiftKey && "shift", key].filter(Boolean).join("+");
      const a = Object.hasOwn(MAP, combo) ? MAP[combo] : null;
      if (a) {
        e.preventDefault(); e.stopPropagation();
        if (a === "pip") { window.__rfPip && window.__rfPip(); } else send(a);
        return;
      }
    }
    let c = null;
    if (ctrl && !e.altKey && ["+", "=", "add"].includes(k)) c = "zoomin";
    else if (ctrl && !e.altKey && ["-", "_", "subtract"].includes(k)) c = "zoomout";
    else if (ctrl && !e.altKey && (k === "0" || e.code === "Digit0" || e.code === "Numpad0")) c = "zoomreset";
    else if (ctrl && e.shiftKey && k === "n") c = "newprivate";
    else if (ctrl && e.shiftKey && k === "t") c = "reopen";
    else if (ctrl && e.shiftKey && k === "b") c = "togglebar";
    else if (ctrl && e.shiftKey && k === "p") { e.preventDefault(); e.stopPropagation(); window.__rfPip && window.__rfPip(); return; }
    else if (ctrl && e.shiftKey && k === "a") c = "tabsearch";
    else if (e.shiftKey && !ctrl && k === "escape") c = "tasks";
    else if (ctrl && k === "tab") c = e.shiftKey ? "prevtab" : "nexttab";
    else if (ctrl && !e.shiftKey && !e.altKey && /^[1-9]$/.test(k)) c = "tab" + k;
    else if (ctrl && !e.shiftKey && !e.altKey) c = ({ t: "new", n: "newwindow", w: "close", l: "focusurl", f: "find", d: "star",
      h: "history", j: "downloads", b: "bookmarks", r: "reload", p: "print", pageup: "prevtab", pagedown: "nexttab" })[k] || null;
    else if (k === "f11") c = "fullscreen";
    else if (k === "f9") c = "reader";
    else if (ctrl && e.shiftKey && k === "s") c = "screenshot";
    else if (k === "f12") c = "devtools";
    else if (k === "f5") c = "reload";
    else if (k === "escape") { send("escape"); return; }
    else if (e.altKey && k === "arrowleft") c = "back";
    else if (e.altKey && k === "arrowright") c = "forward";
    else if (e.altKey && k === "home") c = "home";
    if (!c) return;
    e.preventDefault(); e.stopPropagation(); send(c);
  }, true);
  // Ctrl+S et F2 : seulement si la page ne s'en sert pas elle-même (éditeurs en ligne, tableurs…).
  addEventListener("keydown", (e) => {
    if (!e.isTrusted || !e.key || capturing() || e.defaultPrevented) return;
    const k = e.key.toLowerCase(), ctrl = e.ctrlKey || e.metaKey;
    const c = ctrl && !e.shiftKey && !e.altKey && k === "s" ? "savepage" : !ctrl && !e.shiftKey && !e.altKey && k === "f2" ? "palette" : null;
    if (c) { e.preventDefault(); send(c); }
  });
  addEventListener("wheel", (e) => {
    if (e.ctrlKey && e.isTrusted) { e.preventDefault(); send(e.deltaY < 0 ? "zoomin" : "zoomout"); }
  }, { passive: false, capture: true });
  // Changements d'adresse sans rechargement (YouTube, etc.) : la page envoie son adresse elle-même,
  // car celle de la webview n'est pas toujours à jour au moment où le message arrive.
  let lastLoc = location.href;
  const loc = () => {
    const u = location.href;
    if (u !== lastLoc) { lastLoc = u; post("loc:" + u); }
  };
  // Sur le prototype : couvre aussi les sites qui appellent History.prototype.pushState directement.
  for (const f of ["pushState", "replaceState"]) {
    const orig = History.prototype[f];
    History.prototype[f] = function () { const r = orig.apply(this, arguments); loc(); return r; };
  }
  addEventListener("popstate", loc); addEventListener("hashchange", loc);
  if (window.navigation) navigation.addEventListener("currententrychange", loc);
  // Filet de sécurité pour les changements que rien de tout ça ne signale.
  setInterval(loc, 2000);
  // Image dans l'image : la plus grande vidéo de la page (le raccourci compte comme un geste de l'utilisateur).
  window.__rfPip = () => {
    if (document.pictureInPictureElement) { document.exitPictureInPicture(); return; }
    const v = [...document.querySelectorAll("video")].filter(v => v.readyState > 0)
      .sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0];
    if (!v) { send("pipnone"); return; }
    if (!document.pictureInPictureEnabled) { send("pipfail"); return; }
    v.disablePictureInPicture = false;
    v.requestPictureInPicture().catch(() => send("pipfail"));
  };
  // Lien sous la souris au clic droit, pour le menu de Lynxi (win::setup_context_menu). Une vidéo posée
  // par-dessus une miniature (aperçu de YouTube…) cache son lien à WebView2 : on le cherche dessous.
  // Envoyé dès que le bouton est enfoncé : le menu ne s'ouvre qu'au relâchement.
  const ctxLink = (e) => {
    if (!e.isTrusted || e.button !== 2) return;
    const under = document.elementsFromPoint(e.clientX, e.clientY);
    const link = (n) => n && n.closest && n.closest("a[href]");
    const a = e.composedPath().map(link).find(Boolean) || (under.some((n) => n.tagName === "VIDEO") && under.map(link).find(Boolean));
    send("ctxlink:" + ((a && typeof a.href === "string" && a.href) || ""));
  };
  addEventListener("mousedown", ctxLink, true);
  // Écran partagé : signale quel côté a été cliqué.
  addEventListener("pointerdown", () => send("focused"), true);
  // Icône du site, pour l'onglet.
  const fav = () => {
    if (!location.protocol.startsWith("http")) return;
    const l = document.querySelector('link[rel~="icon"][href], link[rel="apple-touch-icon"][href]');
    post("fav:" + (l ? l.href : location.origin + "/favicon.ico"));
  };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", fav); else fav();
})();"#;

/// Gestionnaire de mots de passe : remplit les formulaires de connexion et propose d'enregistrer.
/// Script des mots de passe, avec les textes du générateur dans la langue de l'interface
/// (générateur absent si le gestionnaire de mots de passe est désactivé).
fn pw_js(lang: &str, enabled: bool) -> String {
    let labels = if enabled {
        json!({
            "title": i18n::tr(lang, "Mot de passe sécurisé suggéré", &[]),
            "use": i18n::tr(lang, "Utiliser", &[]),
            "hint": i18n::tr(lang, "Lynxi le retiendra pour toi.", &[]),
        })
    } else {
        serde_json::Value::Null
    };
    PW_JS.replace("__PWLABELS__", &labels.to_string()).replace("__PWKEY__", pw_key())
}

/// Secret connu seulement du script des mots de passe (gardé dans sa fermeture, jamais dans la
/// page) : un script de la page ne peut pas demander le remplissage à la place de l'utilisateur.
fn pw_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(random_token)
}

const PW_JS: &str = r##"(() => {
  "use strict";
  if (window.top !== window || window.__rfPw || !location.protocol.startsWith("http")) return; window.__rfPw = 1;
  // Lu avant les scripts de la page : elle ne peut pas le remplacer pour lire ce qui est envoyé
  // (window.ipc repasse par chrome.webview.postMessage, qu'une page peut remplacer).
  const wv = window.chrome && window.chrome.webview;
  const send = wv && wv.postMessage ? wv.postMessage.bind(wv) : window.ipc.postMessage.bind(window.ipc);
  const KEY = "__PWKEY__";
  // Champ vraiment visible : un site piégé rend le formulaire transparent, ou minuscule, et le glisse sous un faux
  // bouton pour que le clic remplisse le mot de passe à l'insu de l'utilisateur (« DOM clickjacking »).
  const style = getComputedStyle.bind(window), parent = Object.getOwnPropertyDescriptor(Node.prototype, "parentNode").get;
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    if (r.width < 10 || r.height < 8 || style(el).visibility !== "visible") return false;
    let opacity = 1;
    for (let n = el; n; n = parent.call(n) || n.host) if (n.nodeType === 1) opacity *= +style(n).opacity;
    return opacity > 0.3;
  };
  // Page sécurisée dont le formulaire partirait en clair (http://) : jamais rempli.
  const leaks = (pw) => pw.form && location.protocol === "https:" && /^http:/i.test(String(pw.form.action));
  const pwFields = () => [...document.querySelectorAll('input[type="password"]')].filter(visible);
  const userFor = (pw) => {
    const scope = pw.form || document;
    const inputs = [...scope.querySelectorAll('input')].filter(i => visible(i) && /^(text|email|tel|)$/.test(i.type) && !i.readOnly);
    const before = inputs.filter(i => pw.compareDocumentPosition(i) & Node.DOCUMENT_POSITION_PRECEDING);
    return before.pop() || inputs[0] || null;
  };
  // Lu avant les scripts de la page (qui pourraient le remplacer pour espionner ce qui est rempli).
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  const setValue = (el, v) => {
    valueSetter.call(el, v);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  };
  // Non modifiable : un script de la page ne peut pas le remplacer pour recevoir le mot de passe directement.
  Object.defineProperty(window, "__rfFill", { value: (u, p) => {
    const pw = pwFields()[0]; if (!pw || pw.value || leaks(pw)) return;
    const uf = userFor(pw);
    if (uf && u && !uf.value) setValue(uf, u);
    setValue(pw, p);
  }, writable: false, configurable: false });
  // Remplissage seulement après un vrai geste de l'utilisateur (clic ou clavier) sur le champ
  // du mot de passe ou de l'identifiant : un script de la page (traqueur, pub, faille du site) ne
  // peut ni le déclencher ni récupérer un mot de passe rempli tout seul au chargement.
  let asked = false, lastSent = "";
  const onGesture = (e) => {
    if (asked || !e.isTrusted || !(e.target instanceof HTMLInputElement)) return;
    const pws = pwFields();
    if (pws.some((p) => p === e.target || userFor(p) === e.target)) { asked = true; send("pw:ask:" + KEY); }
  };
  document.addEventListener("pointerdown", onGesture, true);
  document.addEventListener("keyup", onGesture, true);
  const capture = (pw) => {
    if (!pw || !pw.value) return;
    const uf = userFor(pw);
    const msg = JSON.stringify({ u: uf ? uf.value : "", p: pw.value });
    if (msg !== lastSent) { lastSent = msg; send("pw:save:" + KEY + ":" + msg); }
  };
  document.addEventListener("submit", (e) => e.isTrusted && capture(pwFields().find(p => p.form === e.target) || pwFields()[0]), true);
  document.addEventListener("click", (e) => {
    const b = e.isTrusted && e.target.closest && e.target.closest('button, input[type="submit"], [role="button"]');
    if (b && pwFields().some(p => p.value)) capture(pwFields().find(p => p.value));
  }, true);
  document.addEventListener("keydown", (e) => { if (e.isTrusted && e.key === "Enter" && e.target.type === "password") capture(e.target); }, true);

  // ----- Code de validation en deux étapes (2FA) : rempli après un vrai geste sur le champ du code. -----
  const otpField = (el) => el instanceof HTMLInputElement && visible(el) && !el.readOnly && /^(text|tel|number|)$/.test(el.type)
    && (/one-time-code/i.test(el.autocomplete) || /otp|totp|2fa|mfa|one.?time|verification.?code|security.?code|auth.*code|code.?de.?(v[ée]rification|s[ée]curit[ée])|^code$/i
      .test([el.name, el.id, el.placeholder, el.getAttribute("aria-label") || ""].join(" ")));
  let otpAsked = false;
  const onOtp = (e) => { if (otpAsked || !e.isTrusted || !otpField(e.target) || e.target.value) return; otpAsked = true; send("pw:otp:" + KEY); };
  document.addEventListener("pointerdown", onOtp, true);
  document.addEventListener("keyup", onOtp, true);
  Object.defineProperty(window, "__rfOtp", { value: (code) => {
    const f = [...document.querySelectorAll("input")].find((i) => otpField(i) && !i.value); if (f) setValue(f, code);
  }, writable: false, configurable: false });

  // ----- Mot de passe sécurisé suggéré quand on crée un compte (ou change de mot de passe). -----
  const L = __PWLABELS__;
  if (!L) return;
  const scopeOf = (pw) => pw.form || document;
  const newFields = (pw) => {
    let f = [...scopeOf(pw).querySelectorAll('input[type="password"]')].filter(visible).filter((i) => !/current-password/i.test(i.autocomplete));
    if (f.length >= 3) f = f.slice(-2); // ancien mot de passe, nouveau, confirmation
    return f;
  };
  const isNew = (pw) => {
    if (/new-password/i.test(pw.autocomplete)) return true;
    if (/current-password/i.test(pw.autocomplete)) return false;
    if ([...scopeOf(pw).querySelectorAll('input[type="password"]')].filter(visible).length >= 2) return true;
    const sc = scopeOf(pw);
    const hint = [pw.name, pw.id, pw.placeholder, sc.id, sc.action, location.pathname].join(" ").toLowerCase();
    return /sign.?up|register|regist|inscri|creat|cr[ée]er|nouveau|new.?pass|join|enroll/.test(hint);
  };
  const gen = () => {
    const sets = ["abcdefghijkmnopqrstuvwxyz", "ABCDEFGHJKLMNPQRSTUVWXYZ", "23456789", "-_!@$%*+=?"];
    const all = sets.join("");
    const r = crypto.getRandomValues(new Uint32Array(20)), s = crypto.getRandomValues(new Uint32Array(20));
    const out = [...r].map((v, i) => (i < 4 ? sets[i] : all)[v % (i < 4 ? sets[i] : all).length]);
    for (let i = out.length - 1; i > 0; i--) { const j = s[i] % (i + 1); [out[i], out[j]] = [out[j], out[i]]; }
    return out.join("");
  };
  let bubble = null;
  const hide = () => { if (bubble) { bubble.remove(); bubble = null; } };
  document.addEventListener("focusin", (e) => {
    const pw = e.target;
    if (!pw || pw.type !== "password" || pw.value || !isNew(pw)) return;
    hide();
    const value = gen();
    const box = document.createElement("div");
    const r = pw.getBoundingClientRect();
    box.style.cssText = `position:absolute;z-index:2147483647;left:${r.left + scrollX}px;top:${r.bottom + scrollY + 4}px`;
    const sh = box.attachShadow({ mode: "closed" });
    sh.innerHTML = `<style>
      button{all:initial;display:flex;flex-direction:column;gap:3px;min-width:240px;max-width:360px;padding:10px 12px;border-radius:10px;cursor:pointer;
        background:#1f1f1d;color:#f2f1ee;font:13px system-ui,"Segoe UI",sans-serif;box-shadow:0 6px 24px rgba(0,0,0,.35);border:1px solid #3a3a37}
      button:hover{background:#2a2a27}
      b{font-weight:600} code{font:13px Consolas,"Cascadia Code",monospace;color:#ff9a4d;word-break:break-all} span{color:#a9a7a1;font-size:12px}
    </style><button><b></b><code></code><span></span></button>`;
    sh.querySelector("b").textContent = "🔑 " + L.title;
    sh.querySelector("code").textContent = value;
    sh.querySelector("span").textContent = L.use + " · " + L.hint;
    sh.querySelector("button").addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      for (const f of newFields(pw)) setValue(f, value);
      hide();
    });
    document.documentElement.appendChild(box);
    bubble = box;
  }, true);
  document.addEventListener("focusout", (e) => { if (e.target && e.target.type === "password") setTimeout(hide, 200); }, true);
  document.addEventListener("input", (e) => { if (e.target && e.target.type === "password" && e.target.value) hide(); }, true);
})();"##;

/// Commandes qu'une page web a le droit d'envoyer (uniquement des raccourcis clavier).
const PAGE_KEYS: &[&str] = &[
    "new", "newwindow", "newprivate", "close", "nexttab", "prevtab", "focusurl", "find", "star", "history", "downloads",
    "bookmarks", "reload", "zoomin", "zoomout", "zoomreset", "fullscreen", "escape", "back", "forward", "home",
    "loc", "print", "devtools", "reopen", "togglebar", "reader", "screenshot", "tabsearch", "focused", "pipnone", "pipfail", "pipon", "pipoff", "banner", "tasks", "translate", "readlater", "readinglist", "videodl", "savepage", "palette", "qrcode", "hideelement", "readaloud", "panic", "pagetools", "tab1", "tab2", "tab3", "tab4", "tab5", "tab6", "tab7", "tab8", "tab9",
];

/// Commandes sans conséquence, acceptées même sans le secret de `page_key`.
const FREE_KEYS: &[&str] = &["escape", "focused", "pipnone", "pipfail", "pipon", "pipoff", "banner"];

/// Commandes de PAGE_KEYS qui ouvrent quelque chose (onglet, fenêtre, boîte de dialogue) : limitées en nombre.
const HEAVY_KEYS: &[&str] = &[
    "new", "newwindow", "newprivate", "reopen", "print", "devtools", "screenshot", "history", "downloads", "bookmarks",
    "tasks", "translate", "readlater", "readinglist", "fullscreen", "tabsearch", "star", "reader", "videodl",
    "savepage", "palette", "qrcode", "hideelement", "readaloud", "panic", "pagetools",
];

/// Messages envoyés à la boucle d'événements principale.
#[derive(Clone)]
pub enum UserEvent {
    Toolbar(String),             // commande venant de la barre d'outils
    Key(u32, String),            // raccourci clavier venant d'une page
    Load(u32, bool, String),     // (onglet, début du chargement ?, adresse)
    Title(u32, String),          // la page a changé de titre
    NewTab(u32, String),         // une page demande à ouvrir un lien dans un nouvel onglet
    Switch(u32, String),         // la page va vers une adresse qui n'a pas le droit d'être dans la même vue
    #[cfg_attr(not(windows), allow(dead_code))]
    IconAgain(u32, u8),          // le logo de l'onglet n'était pas encore chargé : redemandé (essais restants)
    #[cfg_attr(not(windows), allow(dead_code))]
    EngineUpdated,               // une nouvelle version du moteur web est installée (au prochain lancement)
    #[cfg_attr(not(windows), allow(dead_code))]
    ExtLink(String),             // lien cliqué dans la petite fenêtre d'une extension
    OpenLink(u32, String, bool), // lien choisi dans le menu du clic droit (true : dans une nouvelle fenêtre)
    PageFullscreen(u32, bool),   // une vidéo passe en plein écran
    FindResult(bool),            // résultat de la recherche dans la page
    Downloads,                   // un téléchargement a progressé
    Refresh,                     // les favoris ont changé
    Action(String),              // action d'une page interne (ouvrir un fichier, etc.)
    Icon(u32, String),           // icône du site
    Blocked(u32, u32),           // nombre de pubs/traqueurs bloqués sur la page
    Remote(u64, Vec<String>),    // suggestions du moteur de recherche
    Password(u32, String),       // formulaire de connexion détecté ou envoyé
    Screenshot(Result<String, String>), // capture d'écran enregistrée (chemin) ou erreur
    Reader(String),              // résultat du mode lecture : "open", "closed" ou "none"
    Audio(u32, bool),            // l'onglet joue du son (ou plus)
    Upgrade(u32, String, String), // passage en HTTPS : (onglet, adresse http, adresse https)
    NavDone(u32, bool, bool),    // fin de navigation : (onglet, réussie, annulée)
    Permission(u32, u64, String, String), // un site demande une autorisation : (onglet, id, origine, type)
    #[allow(dead_code)]
    RiskyDownload(u32, u64, String, String), // programme téléchargé à confirmer : (onglet, id, fichier, site)
    ExtInstalled(String, Result<std::path::PathBuf, String>), // extension téléchargée et décompressée
    #[allow(dead_code)]
    ExtAdded(Result<String, String>), // extension chargée par WebView2 (nom ou erreur)
    #[allow(dead_code)]
    ExtList(Vec<(String, String, bool)>), // extensions chargées : (id, nom, activée)
    #[allow(dead_code)]
    ExtChanged,                  // extension activée, désactivée ou supprimée
    #[allow(dead_code)]
    Tasks(Vec<(u32, String, Vec<String>, u64)>), // processus : (pid, type, pages, mémoire)
    Synced(bool, Result<(usize, usize), String>), // synchronisation terminée : (première fois, résultat)
    #[allow(dead_code)]
    Thumb(u32, String),          // miniature d'un onglet (data: URL JPEG)
    Pdf(u32, String),            // un PDF va s'ouvrir : on l'affiche dans le lecteur de Lynxi
    Tor(u8, String),             // connexion à Tor : (avancement en %, erreur éventuelle)
    WinCmd(u32, String),         // commande venant d'une vue d'une fenêtre précise : (fenêtre, commande)
    Open(Vec<String>, instance::Launch), // une autre copie de Lynxi transmet des adresses (et ce qu'elle demande)
    Update(Result<Option<update::Update>, String>, bool), // résultat de la recherche de mise à jour (demandée à la main ?)
    UpdateReady(Result<std::path::PathBuf, String>),      // installateur de la mise à jour téléchargé et vérifié
    #[allow(dead_code)]
    AccelProbe(u32, Option<accel::Request>), // le serveur accepte (ou non) plusieurs connexions pour ce téléchargement
    Video(u32, video::Msg),      // téléchargement de vidéo : (onglet d'où vient la demande, nouvelle)
    Danger(u32, String),         // site connu pour être dangereux, page non ouverte : (onglet, adresse)
    #[cfg_attr(not(windows), allow(dead_code))]
    ClipboardTrap(String),       // commande piégée retirée du presse-papiers
    #[cfg_attr(not(windows), allow(dead_code))]
    PopupClosed(u32, bool),      // nouvelle fenêtre refusée ou refermée : (onglet qui la voulait, vraie petite fenêtre)
    #[cfg_attr(not(windows), allow(dead_code))]
    EngineGone(u32),             // le moteur WebView2 s'est arrêté, tout est gris : (son numéro, voir ENGINE)
    #[cfg_attr(not(windows), allow(dead_code))]
    TabEngineGone(u32),          // le moteur d'un seul onglet (conteneur, autre pays) s'est arrêté
    #[cfg_attr(not(windows), allow(dead_code))]
    AppLink(String),             // lien vers un programme dangereux refusé (adresse)
    Clean(u32, String),          // lien propre : (onglet, adresse sans pistage à ouvrir à la place)
    Cosmetic(u32, String),       // une page demande les règles esthétiques du bloqueur (JSON)
    Picked(u32, String),         // « Masquer cet élément » : sélecteur CSS choisi
    ImportCookies(Arc<Mutex<Vec<cookies::Cookie>>>), // connexions importées d'un autre navigateur, à ajouter au profil
    Media(u32, String),          // lecteur de la page : titre, artiste, image, lecture ou pause (JSON)
    Filters,                     // les listes de filtres ont été rechargées
    #[cfg(not(windows))]
    Rules(Vec<rules::RuleList>), // règles à faire compiler par WebKit (Mac et Linux)
    #[cfg(not(windows))]
    RulesReady,                  // WebKit les a compilées : à poser sur les pages ouvertes
    #[cfg(not(windows))]
    PageCrashed(u32),            // le moteur d'une page s'est arrêté : à recharger
    #[cfg(target_os = "macos")]
    Quit,                        // Quitter, dans le menu de l'application
}

/// Fenêtre à créer (traité dans la boucle d'événements, qui seule peut créer des fenêtres).
enum WinReq {
    /// Nouvelle fenêtre avec ces adresses (aucune : nouvel onglet ; privée ?).
    Urls(Vec<String>, bool),
    /// Détacher cet onglet dans une nouvelle fenêtre.
    Move(u32),
    /// Fenêtre de la session précédente.
    Restore(store::SessionWindow),
}

/// Autorisation demandée par un site, qui attend la réponse de l'utilisateur.
struct PendingPerm {
    tab: u32,
    req: u64,
    origin: String,
    kind: String,
    private: bool,
}

/// État propre à une fenêtre. La fenêtre « courante » est rangée directement dans `App` ;
/// les autres attendent ici et sont échangées avec elle quand un événement les concerne.
struct Win {
    key: u32,
    tabs: Vec<Tab>,
    toolbar: WebView,
    host: Host,
    active: u32,
    find_open: bool,
    fullscreen: bool,
    page_fullscreen: bool,
    strip: Option<WebView>,
    panel_views: std::collections::HashMap<u32, WebView>,
    panel_open: Option<u32>,
    hover: Option<WebView>,
    hover_tab: Option<u32>,
    hover_pos: (f64, f64),
    pending_perm: Option<PendingPerm>,
    popup: Option<Popup>,
    popup_closed: (String, Instant),
    groups: Vec<store::Group>,
    next_group: u32,
    split: Option<(u32, u32)>,
    sidebar: Option<WebView>,
    resize_dir: Option<ResizeDirection>,
    suggest_view: Option<WebView>,
    suggestions: Vec<Suggestion>,
    remote: Vec<String>,
    suggest_sel: Option<usize>,
    suggest_typed: String,
    suggest_gen: u64,
    bar: (f64, f64),
    info: Option<Info>,
    info_seq: u64,
    pending_pw: Option<(String, String, String)>,
    bar_sent: std::cell::Cell<u64>,
    sync_dirty: std::cell::Cell<bool>,
}

impl Win {
    fn new(key: u32, host: Host, toolbar: WebView) -> Win {
        Win {
            key, tabs: Vec::new(), toolbar, host, active: 0, find_open: false, fullscreen: false, page_fullscreen: false,
            strip: None, panel_views: std::collections::HashMap::new(), panel_open: None, hover: None, hover_tab: None,
            hover_pos: (0.0, 0.0), pending_perm: None, popup: None, popup_closed: (String::new(), Instant::now()),
            groups: Vec::new(), next_group: 1, split: None, sidebar: None, resize_dir: None, suggest_view: None,
            suggestions: Vec::new(), remote: Vec::new(), suggest_sel: None, suggest_typed: String::new(), suggest_gen: 0,
            bar: (160.0, 700.0), info: None, info_seq: 0, pending_pw: None, bar_sent: std::cell::Cell::new(0),
            sync_dirty: std::cell::Cell::new(false),
        }
    }
}

macro_rules! swap_window_fields {
    ($app:expr, $w:expr) => {
        swap_window_fields!(@ $app, $w; key, tabs, toolbar, host, active, find_open, fullscreen, page_fullscreen, strip,
            panel_views, panel_open, hover, hover_tab, hover_pos, pending_perm, popup, popup_closed, groups, next_group,
            split, sidebar, resize_dir, suggest_view, suggestions, remote, suggest_sel, suggest_typed, suggest_gen, bar,
            info, info_seq, pending_pw, bar_sent, sync_dirty)
    };
    (@ $app:expr, $w:expr; $($f:ident),*) => { $(std::mem::swap(&mut $app.$f, &mut $w.$f);)* };
}

/// Actions qu'on peut associer à un raccourci personnalisé : (action, nom, raccourci par défaut).
pub const SHORTCUTS: &[(&str, &str, &str)] = &[
    ("new", "Nouvel onglet", "Ctrl+T"),
    ("newprivate", "Nouvel onglet privé", "Ctrl+Maj+N"),
    ("newwindow", "Nouvelle fenêtre", "Ctrl+N"),
    ("close", "Fermer l'onglet", "Ctrl+W"),
    ("reopen", "Rouvrir l'onglet fermé", "Ctrl+Maj+T"),
    ("nexttab", "Onglet suivant", "Ctrl+Tab"),
    ("prevtab", "Onglet précédent", "Ctrl+Maj+Tab"),
    ("tabsearch", "Rechercher un onglet", "Ctrl+Maj+A"),
    ("focusurl", "Aller à la barre d'adresse", "Ctrl+L"),
    ("find", "Rechercher dans la page", "Ctrl+F"),
    ("reload", "Actualiser", "F5"),
    ("back", "Précédent", "Alt+←"),
    ("forward", "Suivant", "Alt+→"),
    ("home", "Accueil", "Alt+Début"),
    ("star", "Ajouter aux favoris", "Ctrl+D"),
    ("readlater", "Ajouter à la liste de lecture", ""),
    ("readinglist", "Liste de lecture", ""),
    ("bookmarks", "Favoris", "Ctrl+B"),
    ("togglebar", "Afficher la barre de favoris", "Ctrl+Maj+B"),
    ("history", "Historique", "Ctrl+H"),
    ("downloads", "Téléchargements", "Ctrl+J"),
    ("reader", "Mode lecture", "F9"),
    ("translate", "Traduire la page", ""),
    ("pip", "Image dans l'image", "Ctrl+Maj+P"),
    ("videodl", "Télécharger la vidéo", ""),
    ("screenshot", "Capture d'écran", "Ctrl+Maj+S"),
    ("savepage", "Enregistrer la page", "Ctrl+S"),
    ("qrcode", "Code QR de la page", ""),
    ("pagetools", "Outils de la page", ""),
    ("hideelement", "Masquer un élément de la page", ""),
    ("readaloud", "Lire à voix haute", ""),
    ("palette", "Palette de commandes", "F2"),
    ("panic", "Bouton panique (couper le son et réduire)", ""),
    ("fullscreen", "Plein écran", "F11"),
    ("zoomin", "Zoom avant", "Ctrl++"),
    ("zoomout", "Zoom arrière", "Ctrl+-"),
    ("zoomreset", "Zoom 100 %", "Ctrl+0"),
    ("print", "Imprimer", "Ctrl+P"),
    ("tasks", "Gestionnaire des tâches", "Maj+Échap"),
    ("devtools", "Outils de développement", "F12"),
];

/// Script des raccourcis avec les raccourcis personnalisés.
fn keys_js(st: &store::Settings) -> String {
    let map: std::collections::HashMap<&String, &String> =
        st.shortcuts.iter().filter(|(_, a)| SHORTCUTS.iter().any(|s| s.0 == a.as_str())).collect();
    let map = script_json(&serde_json::to_string(&map).unwrap_or_else(|_| "{}".into()));
    let mut js = KEYS_JS.replace("__KEYMAP__", &map);
    // Lecture automatique bloquée : dans tous les cadres (les lecteurs intégrés aussi).
    // « Seulement sans le son » : WebView2 a une option pour ça, WebKit non.
    if st.autoplay == "block" || (st.autoplay == "mute" && !cfg!(windows)) {
        js.push_str(&AUTOPLAY_JS.replace("__MUTED_OK__", if st.autoplay == "mute" { "1" } else { "0" }));
    }
    if st.gestures {
        let lang = i18n::resolve(&st.language);
        let t = |s: &str| i18n::tr(&lang, s, &[]);
        let labels = json!({
            "L": t("Précédent"), "R": t("Suivant"), "U": t("Nouvel onglet"), "D": t("Fermer l'onglet"), "UD": t("Actualiser"),
        });
        js.push_str(&GESTURES_JS.replace("__LABELS__", &labels.to_string()));
    }
    if st.video_popout {
        let lang = i18n::resolve(&st.language);
        let label = i18n::tr(&lang, "Vidéo flottante", &[]);
        js.push_str(&POPOUT_JS.replace("__LABEL__", &js_str(&label)));
    }
    js.replace("__PAGEKEY__", page_key())
}

/// Le même script pour les vues de Lynxi (barre d'outils, barre latérale) : leurs commandes sont envoyées sans secret.
fn ui_keys(keys_js: &str) -> String {
    keys_js.replace(page_key(), "")
}

/// Secret des scripts de Lynxi injectés dans les pages, collé devant leurs commandes : une page ne le connaît
/// pas, donc elle ne peut pas ouvrir des onglets, passer en plein écran ou imprimer en se faisant passer
/// pour le clavier.
fn page_key() -> &'static str {
    static KEY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    KEY.get_or_init(|| random_token() + ":")
}

/// Commande envoyée par une page web (« key:… »), si elle a le droit de l'envoyer.
fn page_command(body: &str) -> Option<&str> {
    let k = body.strip_prefix("key:")?;
    match k.strip_prefix(page_key()) {
        Some(k) => PAGE_KEYS.contains(&k).then_some(k),
        None => FREE_KEYS.contains(&k).then_some(k),
    }
}

/// Bouton « Télécharger » au survol d'une vidéo (en haut à droite) : lance « Télécharger la vidéo »
/// pour la page (choix de la qualité). Le clic est envoyé comme un raccourci clavier de la page.
fn video_btn_js(lang: &str) -> String {
    VIDEO_BTN_JS.replace("__LABEL__", &js_str(&i18n::tr(lang, "Télécharger", &[]))).replace("__PAGEKEY__", page_key())
}

const VIDEO_BTN_JS: &str = r##"(() => {
  "use strict";
  if (window.top !== window || window.__lxVdl || !window.ipc || !/^https?:$/.test(location.protocol)) return; window.__lxVdl = 1;
  // Lu avant les scripts de la page : elle ne peut pas le remplacer pour lire ce qui est envoyé.
  const wv = window.chrome && window.chrome.webview;
  const post = wv && wv.postMessage ? wv.postMessage.bind(wv) : window.ipc.postMessage.bind(window.ipc);
  let host = null, btn = null, target = null, timer = 0, raf = 0;
  // Page de la vidéo elle-même : dans un fil d'actualité, l'adresse de l'onglet n'est pas celle de la vidéo.
  const POST = /\/(?:status|statuses|videos?|post|posts|p|reels?|tv|shorts|comments|clip|clips|pin|embed)\/[\w-]{4,}|\/watch\/?\?v=[\w-]+/i;
  const postOf = (v) => {
    const feed = document.querySelectorAll('article,[role="article"]').length > 1;
    const pick = (box, dated) => {
      const links = [...box.querySelectorAll("a[href]")].filter((a) => a.host === location.host && POST.test(a.pathname + a.search));
      // Le lien de la date est celui du message ; sinon le premier (pas dans un article seul : ses liens mènent ailleurs).
      const a = links.find((a) => a.querySelector("time")) || (dated ? null : links[0]);
      if (!a) return "";
      const status = a.pathname.match(/^.*?\/status(?:es)?\/\d+/);
      return a.origin + (status ? status[0] : a.pathname + a.search);
    };
    const box = v.closest('article,[role="article"]');
    if (box) return pick(box, !feed);
    // Page d'une seule vidéo : son adresse suffit.
    const many = document.querySelectorAll("video").length > 1;
    if (POST.test(location.pathname + location.search) || (!many && location.pathname !== "/")) return "";
    const size = v.getBoundingClientRect();
    for (let e = v.parentElement, i = 0; e && e !== document.body && i < 15; e = e.parentElement, i++) {
      // Plus grand que la carte de la vidéo : les liens seraient ceux d'autres vidéos.
      const r = e.getBoundingClientRect();
      if (e.querySelectorAll("video").length > 1 || r.height > size.height * 2.2 || r.width > size.width * 1.8) break;
      const u = pick(e);
      if (u) return u;
    }
    return "";
  };
  const make = () => {
    host = document.createElement("lynxi-videodl");
    host.style.cssText = "all:initial;position:fixed;z-index:2147483647;left:0;top:0;display:none";
    const root = host.attachShadow({ mode: "closed" });
    root.innerHTML = `<style>button{all:initial;box-sizing:border-box;display:flex;align-items:center;gap:7px;height:30px;padding:0 12px;
      border-radius:15px;background:rgba(18,18,18,.82);color:#fff;font:600 12.5px system-ui,"Segoe UI",sans-serif;cursor:pointer;
      box-shadow:0 2px 10px rgba(0,0,0,.35);border:1px solid rgba(255,255,255,.14);backdrop-filter:blur(6px);white-space:nowrap}
      button:hover{background:rgba(38,38,38,.92);border-color:rgba(255,255,255,.3)}svg{width:16px;height:16px}</style>
      <button><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <path d="M12 3v12M7 10l5 5 5-5M4 20h16"/></svg><span></span></button>`;
    btn = root.querySelector("button");
    btn.querySelector("span").textContent = __LABEL__;
    btn.addEventListener("pointerdown", (e) => e.stopPropagation());
    btn.addEventListener("click", (e) => {
      e.preventDefault(); e.stopPropagation(); hide();
      if (!e.isTrusted || !target) return;
      const many = document.querySelectorAll("video").length > 1;
      post("key:__PAGEKEY__videopost:" + JSON.stringify({ u: postOf(target), p: target.poster || "", many }));
    });
    host.addEventListener("mouseenter", () => clearTimeout(timer));
    document.documentElement.appendChild(host);
  };
  const hide = () => { if (host) host.style.display = "none"; };
  const place = (x, y) => {
    raf = 0;
    if (document.fullscreenElement) { hide(); return; }
    if (host && host.matches(":hover")) return;
    const v = [...document.querySelectorAll("video")].find((v) => {
      if (v.readyState === 0) return false;
      const r = v.getBoundingClientRect();
      return r.width >= 240 && r.height >= 135 && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    });
    if (!v) { hide(); return; }
    target = v;
    if (!host) make();
    if (!host.isConnected) document.documentElement.appendChild(host);
    const r = v.getBoundingClientRect();
    host.style.display = "block";
    host.style.left = Math.round(Math.min(r.right, innerWidth) - btn.offsetWidth - 12) + "px";
    host.style.top = Math.round(Math.max(r.top, 0) + 12) + "px";
    clearTimeout(timer);
    timer = setTimeout(hide, 2500);
  };
  addEventListener("mousemove", (e) => {
    if (!raf) { const x = e.clientX, y = e.clientY; raf = requestAnimationFrame(() => place(x, y)); }
  }, { capture: true, passive: true });
  addEventListener("scroll", hide, { capture: true, passive: true });
  document.addEventListener("mouseleave", hide);
})();
"##;

/// Vidéo flottante (comme Opera GX) : un bouton au survol des vidéos les met dans une petite fenêtre
/// (image dans l'image : toujours au premier plan, déplaçable et redimensionnable).
/// `__rfAutoPip` est appelé par Lynxi quand on quitte l'onglet (avec un geste simulé, voir win::auto_pip),
/// `__rfAutoBack` quand on y revient : la vidéo reprend sa place dans la page.
const POPOUT_JS: &str = r##"(() => {
  if (window.top !== window || window.__lxPop || !window.ipc) return; window.__lxPop = 1;
  const send = (c) => window.ipc.postMessage("key:" + c);
  let auto = false;
  document.addEventListener("enterpictureinpicture", () => send("pipon"), true);
  document.addEventListener("leavepictureinpicture", () => { auto = false; send("pipoff"); }, true);
  const big = (v) => { const r = v.getBoundingClientRect(); return r.width >= 200 && r.height >= 112; };
  // Seulement les vraies vidéos (films, séries, animés, vidéos YouTube…) : jamais les flux de vidéos
  // courtes qu'on fait défiler (TikTok, Shorts, Reels…), les vidéos verticales, les boucles et les extraits.
  const shortSite = () => {
    const h = location.hostname.replace(/^(www|m|mobile)\./, ""), p = location.pathname.toLowerCase();
    const on = (d) => h === d || h.endsWith("." + d);
    return ["tiktok.com", "douyin.com", "instagram.com", "snapchat.com", "likee.video", "triller.co", "kuaishou.com"].some(on)
      || (on("youtube.com") && p.startsWith("/shorts"))
      || (on("facebook.com") && /^\/(reel|reels|stories)\b|^\/watch\/reels/.test(p))
      || (on("pinterest.com") || /^pinterest\./.test(h))
      || (on("twitch.tv") && p.includes("/clip"))
      || (on("vk.com") && p.startsWith("/clip"));
  };
  const snapFeed = (v) => {
    for (let e = v.parentElement, i = 0; e && i < 25; e = e.parentElement, i++) {
      const t = getComputedStyle(e).scrollSnapType;
      if (t && t !== "none" && !t.startsWith("x")) return true;
    }
    return false;
  };
  const real = (v) => {
    if (shortSite() || v.loop) return false;
    // Aperçu qui se lance au survol d'une miniature YouTube : ce n'est pas la vidéo qu'on regarde.
    if (v.closest("ytd-video-preview")) return false;
    if (v.videoWidth && v.videoHeight && v.videoWidth < v.videoHeight * 1.15) return false;
    if (Number.isFinite(v.duration) && v.duration > 0 && v.duration < 60) return false;
    return !snapFeed(v);
  };
  const pop = (v) => { v.disablePictureInPicture = false; return v.requestPictureInPicture(); };
  // Fonctions figées : la page ne peut pas les remplacer pour profiter du geste simulé de Lynxi.
  const fix = (name, fn) => Object.defineProperty(window, name, { value: fn, writable: false, configurable: false });
  fix("__rfAutoPip", () => {
    if (document.pictureInPictureElement || !document.pictureInPictureEnabled) return;
    const v = [...document.querySelectorAll("video")]
      .filter((v) => !v.paused && !v.ended && v.readyState > 2 && big(v) && real(v))
      .sort((a, b) => b.clientWidth * b.clientHeight - a.clientWidth * a.clientHeight)[0];
    if (v) pop(v).then(() => { auto = true; }).catch(() => {});
  });
  fix("__rfAutoBack", () => {
    if (auto && document.pictureInPictureElement) document.exitPictureInPicture().catch(() => {});
    auto = false;
  });
  // Bouton au survol, en haut au centre de la vidéo.
  let host = null, btn = null, target = null, timer = 0, raf = 0;
  const make = () => {
    host = document.createElement("lynxi-popout");
    host.style.cssText = "all:initial;position:fixed;z-index:2147483647;left:0;top:0;display:none";
    const root = host.attachShadow({ mode: "closed" });
    root.innerHTML = `<style>button{all:initial;box-sizing:border-box;display:flex;align-items:center;gap:7px;height:30px;padding:0 12px;
      border-radius:15px;background:rgba(18,18,18,.82);color:#fff;font:600 12.5px system-ui,"Segoe UI",sans-serif;cursor:pointer;
      box-shadow:0 2px 10px rgba(0,0,0,.35);border:1px solid rgba(255,255,255,.14);backdrop-filter:blur(6px);white-space:nowrap}
      button:hover{background:rgba(38,38,38,.92);border-color:rgba(255,255,255,.3)}svg{width:16px;height:16px}</style>
      <button title=""><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <rect x="2" y="4" width="20" height="16" rx="2"/><rect x="12" y="11" width="8" height="7" rx="1" fill="currentColor"/></svg><span></span></button>`;
    btn = root.querySelector("button");
    btn.querySelector("span").textContent = __LABEL__;
    btn.addEventListener("pointerdown", (e) => e.stopPropagation());
    btn.addEventListener("click", (e) => {
      e.preventDefault(); e.stopPropagation();
      const v = target; hide();
      if (!v) return;
      if (document.pictureInPictureElement === v) document.exitPictureInPicture().catch(() => {});
      else pop(v).catch(() => send("pipfail"));
    });
    host.addEventListener("mouseenter", () => clearTimeout(timer));
    document.documentElement.appendChild(host);
  };
  const hide = () => { if (host) host.style.display = "none"; target = null; };
  const place = (x, y) => {
    raf = 0;
    if (document.fullscreenElement || !document.pictureInPictureEnabled) { hide(); return; }
    if (host && host.matches(":hover")) return;
    const v = [...document.querySelectorAll("video")].find((v) => {
      if (v.readyState === 0 || !big(v)) return false;
      const r = v.getBoundingClientRect();
      return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    });
    if (!v || !real(v)) { hide(); return; }
    if (!host) make();
    if (!host.isConnected) document.documentElement.appendChild(host);
    const r = v.getBoundingClientRect();
    target = v;
    host.style.display = "block";
    host.style.left = Math.round(r.left + r.width / 2 - btn.offsetWidth / 2) + "px";
    host.style.top = Math.round(Math.max(r.top, 0) + 12) + "px";
    clearTimeout(timer);
    timer = setTimeout(hide, 2500);
  };
  addEventListener("mousemove", (e) => {
    if (!raf) { const x = e.clientX, y = e.clientY; raf = requestAnimationFrame(() => place(x, y)); }
  }, { capture: true, passive: true });
  addEventListener("scroll", hide, { capture: true, passive: true });
  document.addEventListener("mouseleave", hide);
})();
"##;

/// Gestes de la souris : clic droit maintenu puis glisser (← précédent, → suivant, ↑ nouvel onglet,
/// ↓ fermer l'onglet, ↑↓ actualiser). Sans mouvement, le menu du clic droit s'ouvre normalement.
const GESTURES_JS: &str = r##"(() => {
  "use strict";
  if (window.top !== window || window.__lxGest || !window.ipc) return; window.__lxGest = 1;
  // Lu avant les scripts de la page : elle ne peut pas le remplacer pour lire ce qui est envoyé.
  const wv = window.chrome && window.chrome.webview;
  const post = wv && wv.postMessage ? wv.postMessage.bind(wv) : window.ipc.postMessage.bind(window.ipc);
  const LABELS = __LABELS__;
  const ACTIONS = { L: "back", R: "forward", U: "new", D: "close", UD: "reload" };
  let g = null, block = false, ov = null;
  const dirOf = (dx, dy) => Math.abs(dx) > Math.abs(dy) ? (dx > 0 ? "R" : "L") : (dy > 0 ? "D" : "U");
  const ARROWS = { L: "←", R: "→", U: "↑", D: "↓" };
  const draw = () => {
    if (!ov) {
      ov = document.createElement("div");
      ov.style.cssText = "position:fixed;inset:0;z-index:2147483647;pointer-events:none";
      ov.innerHTML = '<svg style="position:absolute;inset:0;width:100%;height:100%"><polyline fill="none" stroke="#ff7a1a" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" opacity=".85"/></svg>'
        + '<div style="position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);background:rgba(20,20,20,.85);color:#fff;font:600 16px system-ui,sans-serif;padding:10px 16px;border-radius:10px;white-space:nowrap"></div>';
      document.documentElement.appendChild(ov);
    }
    ov.querySelector("polyline").setAttribute("points", g.pts.map((p) => p.join(",")).join(" "));
    const label = LABELS[g.path];
    ov.lastChild.textContent = [...g.path].map((d) => ARROWS[d]).join("") + (label ? "  " + label : "");
  };
  const end = () => {
    if (!g) return;
    const action = g.path && ACTIONS[g.path];
    if (g.path) { block = true; setTimeout(() => { block = false; }, 500); }
    if (ov) { ov.remove(); ov = null; }
    g = null;
    if (action) post("key:__PAGEKEY__" + action);
  };
  addEventListener("mousedown", (e) => {
    if (e.button === 2 && e.isTrusted) g = { lx: e.clientX, ly: e.clientY, path: "", pts: [[e.clientX, e.clientY]] };
  }, true);
  addEventListener("mousemove", (e) => {
    if (!g || !e.isTrusted) return;
    if (!(e.buttons & 2)) { end(); return; }
    g.pts.push([e.clientX, e.clientY]);
    const dx = e.clientX - g.lx, dy = e.clientY - g.ly;
    if (Math.hypot(dx, dy) >= 30) {
      const d = dirOf(dx, dy);
      if (g.path.slice(-1) !== d && g.path.length < 4) g.path += d;
      g.lx = e.clientX; g.ly = e.clientY;
    }
    if (g.path) draw();
  }, true);
  addEventListener("mouseup", (e) => { if (e.button === 2 && e.isTrusted) end(); }, true);
  addEventListener("contextmenu", (e) => {
    if (block || (g && g.path)) { e.preventDefault(); e.stopImmediatePropagation(); block = false; }
  }, true);
  addEventListener("blur", () => { if (ov) { ov.remove(); ov = null; } g = null; });
})();
"##;

/// Dossier des extensions décompressées.
fn extensions_dir() -> std::path::PathBuf {
    data_dir().join("extensions")
}

/// Fenêtre surgissante (menu ⋮, menu d'un onglet, recherche d'onglets…).
struct Popup {
    kind: String,
    view: WebView,
    x: f64,
    y: f64,
    w: f64,
}

/// Mode lecture : Readability (Mozilla) + l'affichage de Lynxi.
const READABILITY_JS: &str = include_str!("vendor/Readability.js");
const READER_JS: &str = include_str!("reader.js");

/// Message affiché dans la barre d'information (sous la barre d'adresse).
struct Info {
    id: u64,
    text: String,
    /// (texte du bouton, commande, bouton principal ?)
    buttons: Vec<(String, String, bool)>,
}

/// Une ligne de la liste de suggestions.
struct Suggestion {
    kind: &'static str, // "search", "url", "bookmark", "history"
    title: String,
    sub: String,
    target: String,     // adresse ouverte quand on la choisit
    preview: String,    // texte affiché dans la barre quand on la sélectionne au clavier
}

struct Tab {
    id: u32,
    /// None : onglet restauré pas encore chargé (créé au premier clic).
    view: Option<WebView>,
    icon: String,
    blocked: u32,
    title: String,
    url: String,
    private: bool,
    zoom: f64,
    loading: bool,
    hidden_since: Option<Instant>,
    suspended: bool,
    pinned: bool,
    group: Option<u32>,
    muted: bool,
    audible: bool,
    /// La vidéo de l'onglet est dans une petite fenêtre (image dans l'image) : on ne le met pas en veille.
    pip: bool,
    /// Adresse http d'origine si la page a été passée en HTTPS (pour proposer de revenir en HTTP).
    upgraded: Option<(String, u8)>,
    /// Miniature pour l'aperçu au survol (data: URL).
    thumb: String,
    /// Onglet « dans un autre pays » (passe par Tor) : code du pays.
    country: Option<String>,
    /// Conteneur (cookies et connexions séparés) : son numéro.
    container: Option<u32>,
    /// Nom choisi par l'utilisateur (vide : titre de la page).
    custom_title: String,
    /// Dernière fois que l'utilisateur a regardé l'onglet (date Unix, pour le rangement automatique).
    last_seen: u64,
    /// Ce que joue la page (titre, artiste, image, lecture en cours ?), pour le contrôle du son.
    media: Option<serde_json::Value>,
    /// Dernière position de lecture signalée par la page : (adresse, secondes, en pause ?).
    resume: Option<(String, f64, bool)>,
    /// Position à rétablir quand la page rechargée aura fini de charger.
    seek_on_load: Option<(f64, bool)>,
    /// La vue affiche une page protégée de Lynxi (voir pages::guarded), jamais un site.
    own: bool,
    /// Page affichée avant de changer de vue, pour « Précédent ».
    before: Option<String>,
}

impl Tab {
    /// Ferme la page (l'onglet peut rester, déchargé). À utiliser au lieu de « view = None » : voir win::retire.
    fn close_view(&mut self) {
        if let Some(v) = self.view.take() {
            retire(v, self.id);
        }
    }
}

/// Ferme une page sans faire tomber le moteur (voir win::retire).
fn retire(view: WebView, id: u32) {
    #[cfg(windows)]
    win::retire(view, id);
    #[cfg(not(windows))]
    {
        let _ = id;
        native::forget(&view);
        drop(view);
    }
}

/// Fenêtre + conteneur où sont placées les webviews.
struct Host {
    window: Window,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
}

impl Host {
    /// Fait passer une vue (onglet) d'une autre fenêtre dans celle-ci.
    fn adopt(&self, view: &WebView) {
        #[cfg(windows)]
        {
            use tao::platform::windows::WindowExtWindows;
            use wry::WebViewExtWindows;
            let _ = view.reparent(self.window.hwnd() as isize);
        }
        #[cfg(target_os = "linux")]
        {
            use wry::WebViewExtUnix;
            let _ = view.reparent(&self.fixed);
        }
        #[cfg(target_os = "macos")]
        {
            use tao::platform::macos::WindowExtMacOS;
            use wry::WebViewExtMacOS;
            let _ = view.reparent(self.window.ns_window() as *mut _);
        }
    }

    fn build(&self, builder: WebViewBuilder) -> wry::Result<WebView> {
        #[cfg(target_os = "linux")]
        {
            use wry::WebViewBuilderExtUnix;
            builder.build_gtk(&self.fixed)
        }
        #[cfg(not(target_os = "linux"))]
        {
            builder.build_as_child(&self.window)
        }
    }
}

struct App {
    /// Numéro de la fenêtre courante (les vues l'ajoutent à leurs messages).
    key: u32,
    /// Les autres fenêtres, et le numéro de la prochaine.
    others: Vec<Win>,
    next_key: u32,
    /// Fenêtres à créer après l'événement en cours.
    win_reqs: Vec<WinReq>,
    /// Fenêtre d'un seul onglet déplacée par son onglet : (fenêtre, onglet, début). Lâchée sur la
    /// barre d'onglets d'une autre fenêtre, son onglet y est rattaché.
    merge_drag: Option<(u32, u32, Instant)>,
    /// Fenêtre dont la barre d'onglets est en surbrillance (un onglet peut y être lâché).
    drop_hint: Option<u32>,
    /// Fenêtre à mettre au premier plan après l'événement en cours.
    focus_key: Option<u32>,
    /// « Quitter » : ferme toutes les fenêtres (et pas seulement la courante).
    quit_all: bool,
    tabs: Vec<Tab>,
    toolbar: WebView,
    host: Host,
    context: WebContext,
    proxy: EventLoopProxy<UserEvent>,
    shared_proxy: Arc<Mutex<EventLoopProxy<UserEvent>>>,
    /// Onglets cachés (toutes fenêtres) : ils ne peuvent pas ouvrir de fenêtre ni d'onglet. La vidéo
    /// flottante leur donne un « geste » simulé en les quittant : sans ce verrou, une page pourrait
    /// en profiter pour ouvrir des pubs quand on change d'onglet.
    background_tabs: Arc<Mutex<std::collections::HashSet<u32>>>,
    store: Arc<Mutex<Store>>,
    token: String,
    active: u32,
    next_id: u32,
    find_open: bool,
    fullscreen: bool,
    page_fullscreen: bool,
    /// Options du moteur (fixées au démarrage).
    engine_args: String,
    /// Script de vie privée injecté dans les pages.
    privacy_js: String,
    /// Script des raccourcis clavier (avec les raccourcis personnalisés).
    keys_js: String,
    /// Nombre de passages du minuteur (toutes les 30 s).
    ticks: u64,
    /// Onglet où « Masquer cet élément » attend un clic.
    picking: Option<u32>,
    /// Bouton panique actif (son coupé partout).
    panic: bool,
    /// Synchronisation en cours.
    syncing: bool,
    /// Commande piégée retirée du presse-papiers, que l'utilisateur peut remettre.
    trapped: Option<String>,
    /// Profil ouvert (nom, couleur, nombre de profils).
    profile_state: serde_json::Value,
    /// Tor (onglets « autre pays ») et son contexte de navigation séparé.
    tor: Option<tor::Tor>,
    tor_context: Option<WebContext>,
    tor_protocol: bool,
    /// Conteneurs : un contexte (dossier de données) par conteneur, créé au besoin.
    container_ctx: std::collections::HashMap<u32, WebContext>,
    container_protocol: std::collections::HashSet<u32>,
    /// Effacement des cookies des sites fermés : numéro de la dernière demande, sites visités.
    sweep_gen: u32,
    sweep_origins: std::collections::HashSet<String>,
    /// Pages rechargées après l'arrêt de leur moteur : (onglet, quand).
    #[cfg(not(windows))]
    crashes: Vec<(u32, Instant)>,
    /// Mesure de mémoire demandée par le limiteur (et non par le gestionnaire des tâches).
    ram_check: bool,
    /// Mise à jour proposée (en attente d'un clic sur « Mettre à jour »).
    pending_update: Option<update::Update>,
    /// Vidéo dont on propose les qualités : (onglet, description, onglet privé ?).
    video_pick: Option<(u32, video::Info, bool)>,
    /// Vidéo demandée pendant l'installation des outils : (onglet, adresse).
    video_pending: Option<(u32, String, Vec<video::Media>)>,
    /// Rapport du plantage de la dernière fois, à proposer de signaler.
    crash_report: Option<String>,
    /// Avis « ce site est en plein écran » affiché par-dessus la page : (numéro, vue).
    fs_note: Option<(u64, WebView)>,
    /// Extensions déjà rechargées depuis le disque (voir UserEvent::ExtList).
    #[cfg_attr(not(windows), allow(dead_code))]
    ext_retried: std::collections::HashSet<String>,
    /// Barre du panneau latéral, sites ouverts dans le panneau, site affiché.
    strip: Option<WebView>,
    panel_views: std::collections::HashMap<u32, WebView>,
    panel_open: Option<u32>,
    /// Carte d'aperçu d'un onglet (survol) et l'onglet affiché.
    hover: Option<WebView>,
    hover_tab: Option<u32>,
    hover_pos: (f64, f64),
    /// Autorisation en attente de réponse (identifiant, site, type).
    pending_perm: Option<PendingPerm>,
    popup: Option<Popup>,
    /// Dernière fenêtre surgissante fermée (pour qu'un clic sur son bouton ne la rouvre pas aussitôt).
    popup_closed: (String, Instant),
    groups: Vec<store::Group>,
    next_group: u32,
    /// Écran partagé : (onglet de gauche, onglet de droite).
    split: Option<(u32, u32)>,
    /// Colonne des onglets verticaux.
    sidebar: Option<WebView>,
    /// Sens de redimensionnement sous le pointeur (bordure de la fenêtre).
    resize_dir: Option<ResizeDirection>,
    next_tick: Instant,
    /// Onglets fermés récemment (adresse, titre, position) pour Ctrl+Maj+T.
    closed: Vec<(String, String, usize, Option<u32>)>,
    suggest_view: Option<WebView>,
    suggestions: Vec<Suggestion>,
    remote: Vec<String>,
    suggest_sel: Option<usize>,
    suggest_typed: String,
    suggest_gen: u64,
    /// Position et largeur de la barre d'adresse (pour placer les suggestions).
    bar: (f64, f64),
    /// Langue de l'interface (code comme "fr" ou "en").
    lang: String,
    info: Option<Info>,
    info_seq: u64,
    vault: Arc<Mutex<Vault>>,
    /// Identifiants en attente d'une réponse « Enregistrer ? » : (origine, utilisateur, mot de passe).
    pending_pw: Option<(String, String, String)>,
    bar_sent: std::cell::Cell<u64>,
    /// La barre d'outils de cette fenêtre attend un nouvel état (envoyé au plus ~40 fois par seconde).
    sync_dirty: std::cell::Cell<bool>,
    /// Dernier envoi d'état aux barres d'outils.
    last_flush: Instant,
    /// Session à enregistrer (regroupé : au plus une écriture toutes les 2 s).
    session_dirty: std::cell::Cell<bool>,
    last_session_save: Instant,
    /// Derniers arrêts du moteur WebView2 (voir revive_engine).
    engine_stops: Vec<Instant>,
    /// Onglets privés fermés, et leur pays (« autre pays ») : un lien venu d'une de leurs petites fenêtres reste privé.
    closed_private: std::collections::HashMap<u32, Option<String>>,
    /// Pages créées sans prendre le clavier (voir revive_engine).
    quiet_focus: bool,
    /// Mêmes dates pour les moteurs à part (conteneurs, « autre pays »).
    tab_stops: Vec<Instant>,
    /// Comme Tab::upgraded, pour les sites du panneau latéral.
    panel_upgraded: std::collections::HashMap<u32, Option<(String, u8)>>,
}

/// Options du moteur WebView2 (identiques pour toutes les vues, sinon WebView2 refuse de les créer).
/// Serveurs de DNS sécurisé proposés.
pub const DOH: &[(&str, &str, &str)] = &[
    ("off", "Désactivé (DNS de ta connexion)", ""),
    ("quad9", "Quad9 (Suisse, sans journal)", "https://dns.quad9.net/dns-query"),
    ("cloudflare", "Cloudflare (1.1.1.1)", "https://cloudflare-dns.com/dns-query"),
    ("mullvad", "Mullvad (Suède, sans journal)", "https://dns.mullvad.net/dns-query"),
    ("adguard", "AdGuard (bloque aussi les pubs)", "https://dns.adguard-dns.com/dns-query"),
];

/// Options du moteur WebView2, fixées au démarrage (toutes les vues doivent avoir les mêmes).
fn engine_args(st: &store::Settings) -> String {
    // Fonctions inutiles coupées : mini-menu Edge, SmartScreen (sauf si demandé), Cast, traduction, processus de réserve…
    let mut disable = vec![
        "msWebOOUI", "msPdfOOUI", "MediaRouter", "OptimizationHints",
        "SpareRendererForSitePerProcess", "Translate", "msEdgeTranslate", "InterestFeedContentSuggestions",
        // Le son sort du processus principal du moteur, lancé par Lynxi, et non d'un processus lancé par le moteur :
        // Discord ou OBS, quand ils partagent la fenêtre, ne vont pas le chercher si loin (tools/ci/sound.py le vérifie).
        "AudioServiceOutOfProcess",
    ];
    if !st.smartscreen {
        disable.push("msSmartScreenProtection");
    }
    let mut enable: Vec<String> = Vec::new();
    let mut args = String::from(
        // (Pas de « --disable-component-update » : c'est par là que le moteur reçoit les certificats révoqués.)
        "--disable-background-networking --disable-domain-reliability \
         --disable-sync --no-pings --disable-breakpad --metrics-recording-only",
    );
    if st.eco {
        // Moins de processus de rendu : les onglets d'un même site partagent le leur.
        args.push_str(" --process-per-site --renderer-process-limit=4");
        // JavaScript garde au plus 4 Mo d'objets tout neufs par page avant de faire le ménage. Mesuré (tools/ci/perf.py) :
        // 50 à 80 Mo de moins sur YouTube et TikTok, sans processeur en plus.
        args.push_str(" --js-flags=--max-semi-space-size=4");
    }
    if st.webrtc_protect {
        // WebRTC n'utilise que l'interface publique : l'adresse IP locale n'est pas révélée.
        args.push_str(" --force-webrtc-ip-handling-policy=default_public_interface_only");
    }
    if st.block_third_party_cookies {
        args.push_str(" --test-third-party-cookie-phaseout");
        enable.push("ThirdPartyStoragePartitioning".into());
    }
    if let Some((_, _, url)) = DOH.iter().find(|d| d.0 == st.doh && !d.2.is_empty()) {
        let enc: String = url.chars().map(|c| match c { ':' => "%3A".into(), '/' => "%2F".into(), c => c.to_string() }).collect();
        enable.push(format!("DnsOverHttps:Fallback/true/Templates/{enc}"));
    }
    if st.force_dark {
        enable.push("WebContentsForceDark".into());
    }
    // Lecture automatique : sans son (ou bloquée) tant que l'utilisateur n'a pas cliqué dans la page.
    if st.autoplay != "allow" {
        args.push_str(" --autoplay-policy=document-user-activation-required");
    }
    // Mesures (tools/ci/perf.py) : LYNXI_DEBUG_ARGS="-Fonction +Fonction --option", et « ! » devant pour retirer ce que
    // Lynxi met lui-même. Jamais dans la version publiée.
    #[cfg(debug_assertions)]
    let extra = std::env::var("LYNXI_DEBUG_ARGS").unwrap_or_default();
    #[cfg(debug_assertions)]
    for a in extra.split_whitespace() {
        if let Some(gone) = a.strip_prefix('!') {
            args = args.split_whitespace().filter(|x| !x.starts_with(gone)).collect::<Vec<_>>().join(" ");
            disable.retain(|f| *f != gone);
            enable.retain(|f| f != gone);
        } else if a.starts_with("--") {
            args.push_str(&format!(" {a}"));
        } else if let Some(f) = a.strip_prefix('-') {
            disable.push(f);
        } else if let Some(f) = a.strip_prefix('+') {
            enable.push(f.into());
        }
    }
    args.push_str(&format!(" --disable-features={}", disable.join(",")));
    if !enable.is_empty() {
        args.push_str(&format!(" --enable-features={}", enable.join(",")));
    }
    if measuring_without("options") {
        args = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    }
    // Mesures (tools/ci/perf.py), jamais dans la version publiée.
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("LYNXI_DEBUG_PORT").ok().and_then(|p| p.parse::<u16>().ok()) {
        args.push_str(&format!(" --remote-debugging-port={port} --remote-allow-origins=*"));
    }
    args
}

/// Mesures (tools/ci/perf.py) : LYNXI_OFF coupe une partie de Lynxi (« scripts », « requests », « options », « youtube ») pour
/// voir ce qu'elle coûte. Compilation de développement seulement : la version publiée l'ignore.
pub fn measuring_without(part: &str) -> bool {
    cfg!(debug_assertions) && std::env::var("LYNXI_OFF").is_ok_and(|v| v.split(',').any(|p| p == part))
}

fn with_engine_options<'a>(builder: WebViewBuilder<'a>, args: &str) -> WebViewBuilder<'a> {
    #[cfg(windows)]
    {
        use wry::WebViewBuilderExtWindows;
        // Extensions Chrome autorisées (même réglage pour toutes les vues).
        builder.with_additional_browser_args(args).with_browser_extensions_enabled(true)
    }
    #[cfg(not(windows))]
    let _ = args;
    #[cfg(target_os = "linux")]
    return builder;
    // Mac : les données de chaque profil sont rangées par WebKit, pas dans le dossier de Lynxi.
    #[cfg(target_os = "macos")]
    match mac::store_id(None) {
        Some(id) => wry::WebViewBuilderExtDarwin::with_data_store_identifier(builder, id),
        None => builder,
    }
}

/// Une page ne peut ouvrir que des pages web (pas de fichiers du PC, ni de data:/javascript:).
pub fn openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "blob:http://", "blob:https://"].iter().any(|p| lower.starts_with(p))
}

/// Cette adresse doit-elle s'ouvrir dans une vue à part, avec son propre profil du moteur ?
fn own_view(url: &str) -> bool {
    cfg!(windows) && pages::guarded(url)
}

/// Nom d'un site dans un message ou un titre. Un nom très long garde sa fin, qui dit à qui il appartient :
/// « accounts.google.com.(…).pirate.fr » coupé à droite passerait pour Google.
pub fn shown_host(host: &str) -> String {
    host_end(host, 48)
}

/// Fin d'un nom de site, en `max` caractères.
pub fn host_end(host: &str, max: usize) -> String {
    let n = host.chars().count();
    if n <= max { host.to_string() } else { format!("…{}", host.chars().skip(n + 1 - max).collect::<String>()) }
}

/// Image donnée par un site que l'interface de Lynxi peut charger elle-même : elle le fait sans bloqueur, donc jamais
/// depuis un site dangereux ni depuis un appareil de la maison (une icône « http://192.168.1.1/… » l'atteindrait).
fn image_ok(page: &str, image: &str) -> bool {
    let host = adblock::host_of(image);
    let authority = image.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
    let same = host == adblock::host_of(page);
    !authority.contains('@') && (same || (image.starts_with("https://") && !is_local_host(image))) && !threats::blocked_url(image)
}

/// Les réglages de WebView2 lus dans l'environnement permettent à un autre programme de brancher un espion sur Lynxi
/// (« --remote-debugging-port », méthode courante des voleurs de cookies) ou de remplacer le moteur : ignorés.
fn drop_engine_overrides() {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("WEBVIEW2_") {
            std::env::remove_var(name);
        }
    }
}

/// Première version du moteur sans aucune des failles connues pour avoir servi à des pirates en 2026 (la dernière,
/// CVE-2026-87491, est corrigée dans Chromium 153). À augmenter quand une nouvelle est annoncée.
const ENGINE_SAFE: u32 = 154;

/// Version du moteur web, si elle est trop ancienne pour être sûre.
fn old_engine() -> Option<String> {
    let v = if cfg!(windows) { wry::webview_version().ok()? } else { return None };
    unsafe_engine(&v).then_some(v)
}

fn unsafe_engine(version: &str) -> bool {
    version.split('.').next().and_then(|m| m.parse::<u32>().ok()).is_some_and(|m| m < ENGINE_SAFE)
}

/// Fait quelque chose en sortant d'une fonction, quel que soit le chemin.
#[cfg(windows)]
struct OnDrop<F: Fn()>(F);
#[cfg(windows)]
impl<F: Fn()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Adresse locale (pas de passage forcé en HTTPS).
fn is_local_host(url: &str) -> bool {
    let rest = url.split_once("://").map(|x| x.1).unwrap_or(url);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.starts_with('[') || host.contains(':') {
        return true; // IPv6 ou port explicite
    }
    let h = host.to_ascii_lowercase();
    h.is_empty()
        || h == "localhost"
        || [".localhost", ".local", ".lan", ".home", ".internal", ".test", ".arpa"].iter().any(|s| h.ends_with(s))
        || !h.contains('.')
        || h.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// Script injecté aussi dans les petites fenêtres des sites : Global Privacy Control et empreinte du navigateur.
fn protect_js(st: &store::Settings) -> String {
    let mut js = String::new();
    if st.gpc {
        js.push_str(r#"try { Object.defineProperty(Navigator.prototype, "globalPrivacyControl", { get: () => true, configurable: true });
  Object.defineProperty(Navigator.prototype, "doNotTrack", { get: () => "1", configurable: true }); } catch (e) {}
"#);
    }
    if st.fingerprint {
        // Graine tirée au démarrage : le bruit change à chaque session et d'un site à l'autre.
        static SEED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        let seed = *SEED.get_or_init(|| {
            let mut b = [0u8; 4];
            let _ = getrandom::getrandom(&mut b);
            u32::from_le_bytes(b)
        });
        js.push_str(&FINGERPRINT_JS.replace("__SEED__", &seed.to_string()));
    }
    js
}

/// Script injecté dans les pages : vie privée, refus des bandeaux de cookies, bloqueur, contrôle du son…
fn privacy_js(st: &store::Settings) -> String {
    let mut js = protect_js(st);
    if st.cookie_banners {
        js.push_str(COOKIE_JS);
    }
    // Bloqueur : emplacements de pub masqués (filtres « ## » des listes).
    if st.adblock {
        js.push_str(filters::COSMETIC_JS);
    }
    // Contrôle du son : ce que joue la page (titre, artiste, pochette).
    js.push_str(MEDIA_JS);
    // Filtre d'écran : lumière chaude le soir, niveaux de gris, contraste renforcé.
    let filter = match st.screen_filter.as_str() {
        "warm" => "backdrop-filter:sepia(.35) saturate(.9);background:rgba(255,140,40,.10)",
        "gray" => "backdrop-filter:grayscale(1)",
        "contrast" => "backdrop-filter:contrast(1.3) saturate(1.1)",
        _ => "",
    };
    if !filter.is_empty() {
        js.push_str(&SCREEN_JS.replace("__CSS__", filter));
    }
    // « Mods » : CSS personnalisé appliqué à tous les sites.
    if !st.custom_css.trim().is_empty() {
        js.push_str(&format!(
            "(()=>{{const add=()=>{{const s=document.createElement('style');s.id='lynxi-mod';s.textContent={};(document.head||document.documentElement).appendChild(s);}};if(document.documentElement)add();else addEventListener('DOMContentLoaded',add);}})();",
            serde_json::to_string(&st.custom_css).unwrap_or_default()
        ));
    }
    js
}

/// Contrôle du son : retient les commandes du lecteur de la page (navigator.mediaSession) et
/// signale à Lynxi ce qui joue. Lynxi appelle __lxMedia("toggle" | "next" | "prev").
const MEDIA_JS: &str = r#"(() => {
  if (window.top !== window || window.__lxMedia || !location.protocol.startsWith("http")) return;
  const ms = navigator.mediaSession, handlers = {};
  if (ms && ms.setActionHandler) {
    const orig = ms.setActionHandler.bind(ms);
    try { ms.setActionHandler = (a, h) => { handlers[a] = h; return orig(a, h); }; } catch (e) {}
  }
  const all = () => [...document.querySelectorAll("video,audio")].filter(m => m.readyState > 0);
  const main = () => all().find(m => !m.paused) || all().sort((a, b) => (b.duration || 0) - (a.duration || 0))[0];
  let last = "";
  const report = () => {
    const m = main(), md = ms && ms.metadata, art = md && md.artwork && md.artwork.length ? md.artwork[md.artwork.length - 1].src : "";
    if (!m && !md) return;
    const s = JSON.stringify({ t: (md && md.title) || document.title, a: (md && md.artist) || "", img: art || "",
      p: !!m && !m.paused, n: !!handlers.nexttrack, b: !!handlers.previoustrack });
    if (s !== last) { last = s; window.ipc.postMessage("media:" + s); }
  };
  addEventListener("play", () => setTimeout(report, 300), true);
  addEventListener("pause", () => setTimeout(report, 150), true);
  addEventListener("loadedmetadata", () => setTimeout(report, 600), true);
  // Reprise de lecture : où en est la vidéo (ou le son) principal, pour y revenir si l'onglet est
  // déchargé pendant sa mise en veille. Seulement les vraies vidéos (pas les boucles ni les directs).
  let lastPos = "";
  const pos = () => {
    const m = main();
    if (!m || m.loop || !isFinite(m.duration) || m.duration < 60) return;
    const t = m.currentTime > m.duration - 10 ? 0 : Math.floor(m.currentTime);
    const s = JSON.stringify({ u: location.href, t, p: m.paused });
    if (s !== lastPos) { lastPos = s; window.ipc.postMessage("pos:" + s); }
  };
  addEventListener("pause", () => setTimeout(pos, 100), true);
  addEventListener("seeked", pos, true);
  document.addEventListener("visibilitychange", pos);
  addEventListener("pagehide", pos);
  setInterval(() => { const m = main(); if (m && !m.paused) pos(); }, 10000);
  Object.defineProperty(window, "__lxMedia", { value: (c) => {
    try {
      if (c === "next" && handlers.nexttrack) handlers.nexttrack({ action: "nexttrack" });
      else if (c === "prev" && handlers.previoustrack) handlers.previoustrack({ action: "previoustrack" });
      else if (c === "pause") { for (const m of all()) if (!m.paused) m.pause(); }
      else if (c === "toggle") {
        const m = main();
        if (m && m.paused) { handlers.play ? handlers.play({ action: "play" }) : m.play(); }
        else if (m) { handlers.pause ? handlers.pause({ action: "pause" }) : m.pause(); }
      }
    } catch (e) {}
    setTimeout(report, 400);
  }});
})();
"#;

/// Reprise de lecture après le rechargement d'un onglet déchargé : la vidéo revient à sa position
/// (et reste en pause si elle l'était). On attend la vraie vidéo (plus longue que la position :
/// pas une pub) et on vérifie encore un peu, car certains lecteurs reviennent au début juste après.
const RESUME_JS: &str = r#"((pos, paused) => {
  let tries = 0, done = 0, user = false;
  const touched = () => { user = true; };
  addEventListener("pointerdown", touched, { capture: true, once: true });
  addEventListener("keydown", touched, { capture: true, once: true });
  const tick = () => {
    if (user || ++tries > 80) return;
    const m = [...document.querySelectorAll("video,audio")]
      .filter(v => v.readyState > 0 && isFinite(v.duration) && v.duration > pos)
      .sort((a, b) => b.duration - a.duration)[0];
    if (!m) { setTimeout(tick, 500); return; }
    if (Math.abs(m.currentTime - pos) > 3) m.currentTime = pos;
    if (paused && !m.paused) m.pause();
    if (++done < 5) setTimeout(tick, 1000);
  };
  tick();
})(__POS__, __PAUSED__);"#;

/// « Masquer un élément » : surligne l'élément sous la souris ; un clic le masque et envoie
/// son sélecteur CSS à Lynxi (qui en fait une règle « site##sélecteur »).
const PICKER_JS: &str = r##"(() => {
  if (window.__lxPick) return; window.__lxPick = 1;
  const box = document.createElement("div"), tip = document.createElement("div");
  box.style.cssText = "position:fixed;pointer-events:none;z-index:2147483647;background:rgba(0,170,255,.22);outline:2px solid #0af;border-radius:2px";
  tip.style.cssText = "position:fixed;left:50%;top:12px;transform:translateX(-50%);z-index:2147483647;background:#1d1d1f;color:#fff;font:13px system-ui,Segoe UI,sans-serif;padding:8px 14px;border-radius:8px;pointer-events:none;box-shadow:0 4px 18px rgba(0,0,0,.3)";
  tip.textContent = __HINT__;
  document.documentElement.append(box, tip);
  let cur = null;
  const ok = (s) => /^[A-Za-z_][\w-]*$/.test(s) && s.length < 40;
  const selector = (el) => {
    const parts = [];
    while (el && el.nodeType === 1 && el !== document.documentElement && el !== document.body && parts.length < 5) {
      if (el.id && ok(el.id) && !/\d{3}/.test(el.id)) { parts.unshift("#" + el.id); break; }
      let p = el.tagName.toLowerCase();
      const cls = [...el.classList].filter(ok).slice(0, 2);
      if (cls.length) p += "." + cls.join(".");
      const parent = el.parentElement;
      if (parent && [...parent.children].filter((c) => c.matches(p)).length > 1)
        p += ":nth-of-type(" + ([...parent.children].filter((c) => c.tagName === el.tagName).indexOf(el) + 1) + ")";
      parts.unshift(p);
      el = el.parentElement;
    }
    return parts.join(" > ");
  };
  const move = (e) => {
    const el = document.elementFromPoint(e.clientX, e.clientY);
    if (!el || el === box || el === tip || el === document.documentElement || el === document.body) return;
    cur = el; const r = el.getBoundingClientRect();
    Object.assign(box.style, { left: r.left + "px", top: r.top + "px", width: r.width + "px", height: r.height + "px" });
  };
  const block = (e) => { e.preventDefault(); e.stopPropagation(); };
  const stop = () => {
    removeEventListener("mousemove", move, true); removeEventListener("click", click, true); removeEventListener("keydown", key, true);
    for (const t of ["mousedown", "mouseup", "pointerdown", "pointerup"]) removeEventListener(t, block, true);
    box.remove(); tip.remove(); window.__lxPick = 0;
  };
  const click = (e) => {
    block(e); if (!cur) return;
    const s = selector(cur); cur.style.setProperty("display", "none", "important"); stop();
    window.ipc.postMessage("pick:" + s);
  };
  const key = (e) => { if (e.key === "Escape") { block(e); stop(); window.ipc.postMessage("pick:"); } };
  addEventListener("mousemove", move, true); addEventListener("click", click, true); addEventListener("keydown", key, true);
  for (const t of ["mousedown", "mouseup", "pointerdown", "pointerup"]) addEventListener(t, block, true);
})();
"##;

/// Lecture automatique bloquée : une vidéo ne démarre pas toute seule tant que l'utilisateur
/// n'a pas cliqué ou tapé dans la page (même règle que Firefox « Bloquer audio et vidéo »).
const AUTOPLAY_JS: &str = r#"(() => {
  if (window.__lxAutoplay) return; window.__lxAutoplay = 1;
  const active = () => navigator.userActivation ? navigator.userActivation.hasBeenActive : false;
  addEventListener("play", (e) => { const m = e.target; if (m instanceof HTMLMediaElement && !active() && !(__MUTED_OK__ && (m.muted || !m.volume))) m.pause(); }, true);
})();
"#;

#[cfg(not(windows))]
const NO_WEBRTC_JS: &str = r#"for (const k of ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCSessionDescription", "RTCIceCandidate"])
  try { Object.defineProperty(window, k, { value: undefined, writable: false, configurable: false }); } catch {}
"#;

/// Filtre d'écran : un calque qui laisse passer les clics, posé sur toute la page.
const SCREEN_JS: &str = r#"(() => {
  if (window.top !== window || window.__lxScreen) return; window.__lxScreen = 1;
  const add = () => {
    if (document.getElementById("lx-screen")) return;
    const d = document.createElement("div"); d.id = "lx-screen";
    d.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483647;__CSS__";
    document.documentElement.appendChild(d);
  };
  if (document.documentElement) add();
  addEventListener("DOMContentLoaded", add);
  setInterval(add, 3000);
})();
"#;

/// Brouille l'empreinte du navigateur : un bruit invisible et stable pour un même site pendant
/// la session (canvas, audio), carte graphique et matériel présentés comme ceux d'un PC courant.
const FINGERPRINT_JS: &str = r##"(() => {
  if (window.__lxFp) return; window.__lxFp = 1;
  let h = __SEED__ >>> 0;
  for (const c of (location.hostname || "local")) h = Math.imul(h ^ c.charCodeAt(0), 2654435761) >>> 0;
  const rnd = (i) => { let x = (h ^ Math.imul(i + 1, 0x9E3779B1)) >>> 0; x ^= x >>> 16; x = Math.imul(x, 0x85EBCA6B) >>> 0; x ^= x >>> 13; x = Math.imul(x, 0xC2B2AE35) >>> 0; return (x ^ (x >>> 16)) >>> 0; };
  // Les fonctions remplacées se présentent comme des fonctions natives.
  const native = new WeakMap();
  const fts = Function.prototype.toString;
  const wrap = (proto, name, make) => {
    const orig = proto && proto[name]; if (typeof orig !== "function") return;
    const f = make(orig); native.set(f, fts.call(orig));
    try { Object.defineProperty(proto, name, { value: f, configurable: true, writable: true }); } catch (e) {}
  };
  try {
    const ts = function toString() { return native.has(this) ? native.get(this) : fts.call(this); };
    native.set(ts, fts.call(fts));
    Object.defineProperty(Function.prototype, "toString", { value: ts, configurable: true, writable: true });
  } catch (e) {}

  // ----- Canvas : quelques pixels changent d'une unité (invisible à l'œil). -----
  const noise = (data, w, hgt) => {
    const n = w * hgt; if (!n || n > 4000000) return;
    const count = 8 + Math.floor(n / 1500);
    for (let k = 0; k < count; k++) {
      const p = (rnd(k) % n) * 4; if (data[p + 3] === 0) continue;
      const ch = rnd(k + 7919) % 3; data[p + ch] = data[p + ch] ^ 1;
    }
  };
  const C2D = window.CanvasRenderingContext2D && CanvasRenderingContext2D.prototype;
  const origGet = C2D && C2D.getImageData;
  wrap(C2D, "getImageData", (orig) => function getImageData(...a) {
    const img = orig.apply(this, a); try { noise(img.data, img.width, img.height); } catch (e) {} return img;
  });
  const noisyCopy = (canvas) => {
    const w = canvas.width, hgt = canvas.height;
    if (!w || !hgt || w * hgt > 4000000 || !origGet) return null;
    try {
      const ctx = canvas.getContext("2d"); if (!ctx) return null;
      const img = origGet.call(ctx, 0, 0, w, hgt); noise(img.data, w, hgt);
      const c = document.createElement("canvas"); c.width = w; c.height = hgt;
      c.getContext("2d").putImageData(img, 0, 0); return c;
    } catch (e) { return null; }
  };
  const HC = window.HTMLCanvasElement && HTMLCanvasElement.prototype;
  wrap(HC, "toDataURL", (orig) => function toDataURL(...a) { const c = noisyCopy(this); return orig.apply(c || this, a); });
  wrap(HC, "toBlob", (orig) => function toBlob(...a) { const c = noisyCopy(this); return orig.apply(c || this, a); });

  // ----- WebGL : carte graphique courante (Intel), au lieu du modèle exact. -----
  for (const G of [window.WebGLRenderingContext, window.WebGL2RenderingContext]) {
    wrap(G && G.prototype, "getParameter", (orig) => function getParameter(p) {
      if (p === 37445) return "Google Inc. (Intel)";
      if (p === 37446) return "ANGLE (Intel, Intel(R) UHD Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)";
      return orig.call(this, p);
    });
  }

  // ----- Audio : bruit infime (inaudible) dans les échantillons lus. -----
  const seen = new WeakSet();
  wrap(window.AudioBuffer && AudioBuffer.prototype, "getChannelData", (orig) => function getChannelData(ch) {
    const d = orig.call(this, ch);
    if (!seen.has(d)) { seen.add(d); for (let i = 0; i < d.length; i += 97) d[i] += ((rnd(i) % 1000) - 500) * 1e-10; }
    return d;
  });
  wrap(window.AnalyserNode && AnalyserNode.prototype, "getFloatFrequencyData", (orig) => function getFloatFrequencyData(arr) {
    orig.call(this, arr); for (let i = 0; i < arr.length; i += 7) arr[i] += ((rnd(i) % 100) - 50) * 1e-5;
  });

  // ----- Matériel : valeurs les plus répandues. -----
  try { Object.defineProperty(Navigator.prototype, "hardwareConcurrency", { get: () => 8, configurable: true }); } catch (e) {}
  try { if ("deviceMemory" in Navigator.prototype) Object.defineProperty(Navigator.prototype, "deviceMemory", { get: () => 8, configurable: true }); } catch (e) {}
})();
"##;

/// Refuse les bandeaux de cookies : boutons des outils de consentement connus, puis boutons « Tout refuser ».
const COOKIE_JS: &str = r##"(() => {
  if (window.__rfCk || !location.protocol.startsWith("http")) return; window.__rfCk = 1;
  const SEL = ["#onetrust-reject-all-handler", "#didomi-notice-disagree-button", ".didomi-continue-without-agreeing",
    "#CybotCookiebotDialogBodyButtonDecline", "#CybotCookiebotDialogBodyLevelButtonLevelOptinDeclineAll",
    ".qc-cmp2-summary-buttons button[mode=secondary]", "#axeptio_btn_dismiss", "#truste-consent-required",
    "button.sp_choice_type_REJECT_ALL", ".cm-btn-decline", ".cmplz-deny", ".cky-btn-reject", ".osano-cm-denyAll",
    "#tarteaucitronAllDenied2", ".fc-cta-do-not-consent", "[data-testid=uc-deny-all-button]", "#sd-cmp button[data-action=reject]",
    ".iubenda-cs-reject-btn", "#cookiescript_reject", ".cc-deny", ".js-cookie-consent-reject", "#onetrust-pc-btn-handler ~ #onetrust-reject-all-handler"];
  const WORDS = /^(tout refuser|refuser tout|tout rejeter|rejeter tout|refuser|refuser et fermer|continuer sans accepter|reject all|reject|decline all|decline|deny all|deny|refuse all|only necessary|necessary only|use necessary cookies only|accept only essential|nur notwendige|alle ablehnen|ablehnen|rechazar todo|rechazar|rifiuta tutto|rifiuta|rejeitar tudo|rejeitar|recusar|отклонить все|отклонить|全部拒绝|拒绝|すべて拒否|拒否|رفض الكل|رفض|uniquement les cookies nécessaires|seulement les cookies nécessaires|cookies nécessaires uniquement)$/i;
  const ZONE = /cookie|consent|gdpr|rgpd|cmp|privacy|didomi|onetrust|banner|tarteaucitron|axeptio|sp_message|usercentrics/i;
  let done = false, tries = 0;
  // Pages de consentement dédiées (consent.google.com, consent.youtube.com…).
  const consentSite = /^consent\./.test(location.hostname);
  const visible = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
  const click = (el) => { done = true; el.click(); try { window.ipc && window.ipc.postMessage("key:banner"); } catch (e) {} };
  const zoneOf = (el) => { for (let p = el, i = 0; p && i < 12; p = p.parentElement, i++) if (ZONE.test((p.id || "") + " " + (typeof p.className === "string" ? p.className : "") + " " + (p.getAttribute && (p.getAttribute("aria-label") || "")))) return true; return false; };
  const scan = (root) => {
    for (const s of SEL) { const el = root.querySelector(s); if (el && visible(el)) { click(el); return true; } }
    for (const el of root.querySelectorAll("button, [role=button], a.button, a[class*=btn], input[type=button], input[type=submit]")) {
      const t = (el.innerText || el.value || "").trim().replace(/\s+/g, " ");
      if (t.length < 40 && WORDS.test(t) && visible(el) && (consentSite || zoneOf(el))) { click(el); return true; }
    }
    for (const host of root.querySelectorAll("#usercentrics-root, #cmpwrapper, [id*=consent]")) if (host.shadowRoot && scan(host.shadowRoot)) return true;
    return false;
  };
  const run = () => { if (done || tries++ > 40) { obs && obs.disconnect(); return; } scan(document); };
  let obs = null, timer = 0;
  const start = () => {
    run();
    obs = new MutationObserver(() => { if (!timer) timer = setTimeout(() => { timer = 0; run(); }, 400); });
    obs.observe(document.documentElement, { childList: true, subtree: true });
    setTimeout(() => obs && obs.disconnect(), 15000);
  };
  if (document.readyState === "loading") addEventListener("DOMContentLoaded", start); else start();
})();
"##;

/// Mode sombre ou clair annoncé aux sites (Mac et Linux : celui de la fenêtre).
#[cfg(not(windows))]
fn site_theme(st: &store::Settings) -> Option<tao::window::Theme> {
    match st.color_scheme.as_str() {
        "dark" => Some(tao::window::Theme::Dark),
        "light" => Some(tao::window::Theme::Light),
        #[cfg(target_os = "linux")]
        _ => Some(if linux::system_dark() { tao::window::Theme::Dark } else { tao::window::Theme::Light }),
        #[cfg(target_os = "macos")]
        _ => None,
    }
}

/// Lynxi est-il le navigateur par défaut ? Rien si on ne peut pas le savoir ni le changer (Mac et Linux, sans installation).
pub fn is_default_browser() -> Option<bool> {
    #[cfg(windows)]
    return Some(win::is_default_browser());
    #[cfg(not(windows))]
    native::is_default_browser()
}

/// Pages internes enregistrées sous un ancien nom (rustfox://…, lynxeye://…) : nouvelle adresse.
fn migrate_url(url: &str) -> String {
    let mut url = url.to_string();
    for old in ["rustfox", "lynxeye"] {
        url = url.replace(&format!("http://{old}.localhost/"), &internal_url("")).replace(&format!("{old}://localhost/"), &internal_url(""));
    }
    url
}

/// Fenêtre sans cadre Windows : les onglets prennent la place de la barre de titre (comme Chrome).
fn build_host(target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, near: Option<&Window>) -> Option<Host> {
    let mut builder = WindowBuilder::new()
        .with_title("Lynxi")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(520.0, 320.0))
        .with_decorations(false)
        .with_visible(false)
        .with_window_icon(Icon::from_rgba(include_bytes!("../assets/icon64.rgba").to_vec(), 64, 64).ok());
    // Nouvelle fenêtre : même taille que la courante, un peu décalée.
    if let Some(w) = near {
        builder = builder.with_inner_size(w.inner_size());
        if let Ok(pos) = w.outer_position() {
            builder = builder.with_position(tao::dpi::PhysicalPosition::new(pos.x + 36, pos.y + 36));
        }
    }
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        builder.with_undecorated_shadow(true)
    };
    // Mac : les trois boutons ronds de macOS, posés sur la barre d'onglets.
    #[cfg(target_os = "macos")]
    let builder = {
        use tao::platform::macos::WindowBuilderExtMacOS;
        builder
            .with_decorations(true)
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
            .with_traffic_light_inset(LogicalPosition::new(13.0, 19.0))
            .with_automatic_window_tabbing(false)
    };
    let window = builder.build(target).ok()?;

    #[cfg(target_os = "linux")]
    let fixed = {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        let fixed = gtk::Fixed::new();
        let vbox = window.default_vbox()?;
        vbox.pack_start(&fixed, true, true, 0);
        fixed.show_all();
        fixed
    };

    Some(Host {
        window,
        #[cfg(target_os = "linux")]
        fixed,
    })
}

/// Message venant bien de l'interface de Lynxi (barre d'onglets, menus…), chargée depuis du HTML intégré.
/// Si une de ces vues se retrouvait sur un vrai site (lien glissé dessus, par exemple), ce site ne doit
/// pas pouvoir piloter le navigateur.
/// Ces vues sont chargées avec du HTML en mémoire : leur adresse est alors « about:blank » (sans
/// schéma pour le lecteur d'adresses, hôte « about »). Tout le reste (sites, fichiers, pages
/// d'extension, javascript:…) est refusé.
fn from_chrome(req: &wry::http::Request<String>) -> bool {
    chrome_uri(req.uri())
}

fn chrome_uri(uri: &wry::http::Uri) -> bool {
    uri.scheme_str().is_none() && uri.host() == Some("about")
}

/// Barre d'onglets et d'adresse d'une fenêtre (ses messages portent le numéro de la fenêtre).
fn build_toolbar(
    host: &Host,
    context: &mut WebContext,
    engine_args: &str,
    html: &str,
    (r, g, b): (u8, u8, u8),
    proxy: EventLoopProxy<UserEvent>,
    key: u32,
    focus: bool,
) -> wry::Result<WebView> {
    #[cfg(windows)]
    let p = proxy.clone();
    let view = host.build(
        with_engine_options(WebViewBuilder::new_with_web_context(context), engine_args)
            .with_bounds(rect(0.0, 0.0, 100.0, TABS_H + NAV_H))
            .with_focused(focus)
            .with_html(html)
            // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
            .with_drag_drop_handler(|_| true)
            .with_background_color((r, g, b, 255))
            .with_ipc_handler(move |req| {
                if !from_chrome(&req) { return; }
                let msg = req.body();
                let msg = msg.strip_prefix("key:").unwrap_or(msg);
                let _ = proxy.send_event(UserEvent::WinCmd(key, msg.to_string()));
            }),
    )?;
    #[cfg(windows)]
    {
        let gone = UserEvent::EngineGone(ENGINE.load(std::sync::atomic::Ordering::Relaxed));
        win::watch_engine(&view, format!("fenêtre {key}"), Some((p, gone)));
    }
    Ok(view)
}

fn main() -> wry::Result<()> {
    drop_engine_overrides();
    profiles::init_from_args();
    adblock::warm_up();
    let startup_urls = instance::startup_urls();
    let launch = instance::startup_launch();
    // Ce profil est déjà ouvert : on lui passe les liens (ou une nouvelle fenêtre) et on s'arrête là.
    if !profiles::lock(&data_dir()) {
        if instance::send_to_running(&data_dir(), &startup_urls, launch) {
            return Ok(());
        }
        #[cfg(windows)]
        win::alert(&i18n::tr(
            &i18n::resolve("auto"),
            "Lynxi est déjà ouvert avec ce profil.\n\nS'il n'apparaît pas à l'écran, ferme « lynxi.exe » dans le Gestionnaire des tâches (Ctrl+Maj+Échap), puis relance Lynxi.",
            &[],
        ));
        return Ok(());
    }
    crash::install(&data_dir());
    let crash_report = crash::take_report(&data_dir());
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    instance::listen(data_dir(), proxy.clone());
    let host = build_host(&event_loop, None).expect("impossible de créer la fenêtre");

    let dir = data_dir();
    let _ = std::fs::create_dir_all(dir.join("profil"));
    extensions::shield_installed(&extensions_dir());
    let store = Arc::new(Mutex::new(Store::open(dir.join("profil"))));
    accel::set_limit(store.lock().unwrap().settings.dl_limit_kb as u64 * 1024);
    video::init(base_dir().join("tools"));
    // Sites dangereux : la liste gardée sur le disque est relue tout de suite, et le premier onglet l'attend.
    {
        let on = store.lock().unwrap().settings.threats;
        threats::starting();
        std::thread::spawn(move || threats::refresh(on, &data_dir().join("filters")));
    }
    let vault = Arc::new(Mutex::new(Vault::open(dir.join("profil"))));

    // « Effacer à la fermeture » : cookies, cache et données des sites sont supprimés au démarrage suivant.
    if store.lock().unwrap().settings.clear_on_exit {
        wipe_web_data(&dir);
    }
    // Onglets « autre pays » : leur dossier ne doit rien garder d'une fois sur l'autre.
    let _ = std::fs::remove_dir_all(dir.join("tor-web"));
    // Conteneurs supprimés : leurs données (cookies, cache…) sont effacées.
    {
        let ids: Vec<String> = store.lock().unwrap().settings.containers.iter().map(|c| c.id.to_string()).collect();
        if let Ok(entries) = std::fs::read_dir(dir.join("containers")) {
            for e in entries.flatten() {
                if !ids.contains(&e.file_name().to_string_lossy().to_string()) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    }
    let engine_args = engine_args(&store.lock().unwrap().settings);
    let privacy_script = privacy_js(&store.lock().unwrap().settings);
    let keys_script = keys_js(&store.lock().unwrap().settings);
    let mut context = WebContext::new(Some(dir));
    #[cfg(not(windows))]
    {
        let lists = rules::last(&filters::dir(), store.lock().unwrap().settings.adblock);
        if !lists.is_empty() {
            native::load_rules(lists, &base_dir().join("webkit-rules"), proxy.clone());
        }
    }
    let lang = i18n::resolve(&store.lock().unwrap().settings.language);
    let head = theme::head(&store.lock().unwrap().settings);
    {
        let (r, g, b) = theme::background(&store.lock().unwrap().settings);
        host.window.set_background_color(Some((r, g, b, 255)));
        #[cfg(not(windows))]
        host.window.set_theme(site_theme(&store.lock().unwrap().settings));
    }

    let toolbar = build_toolbar(
        &host,
        &mut context,
        &engine_args,
        &toolbar_html(&head, &ui_keys(&keys_script)),
        theme::background(&store.lock().unwrap().settings),
        proxy.clone(),
        1,
        true,
    );
    // Sans moteur WebView2 qui fonctionne, Lynxi ne peut rien afficher : on le dit au lieu de se fermer en silence.
    let toolbar = match toolbar {
        Ok(t) => t,
        Err(e) => {
            #[cfg(windows)]
            win::alert(&i18n::tr(
                &i18n::resolve("auto"),
                "Lynxi n'arrive pas à démarrer Microsoft Edge WebView2 :\n{0}\n\nRéinstalle WebView2 depuis le site de Microsoft (« WebView2 Runtime »), puis relance Lynxi.",
                &[&e.to_string()],
            ));
            #[cfg(not(windows))]
            eprintln!("WebKit ne démarre pas : {e}");
            return Err(e);
        }
    };
    #[cfg(target_os = "macos")]
    {
        let st = store.lock().unwrap();
        if st.settings.clear_on_exit {
            mac::wipe(&toolbar, st.settings.containers.iter().map(|c| c.id));
        }
    }

    let mut app = App {
        key: 1,
        others: Vec::new(),
        next_key: 2,
        win_reqs: Vec::new(),
        merge_drag: None,
        drop_hint: None,
        focus_key: None,
        quit_all: false,
        tabs: Vec::new(),
        toolbar,
        host,
        context,
        shared_proxy: Arc::new(Mutex::new(proxy.clone())),
        background_tabs: Arc::new(Mutex::new(std::collections::HashSet::new())),
        proxy,
        store,
        token: random_token(),
        active: 0,
        next_id: 1,
        find_open: false,
        fullscreen: false,
        page_fullscreen: false,
        engine_args: engine_args.clone(),
        privacy_js: privacy_script,
        keys_js: keys_script.clone(),
        ticks: 0,
        picking: None,
        panic: false,
        syncing: false,
        trapped: None,
        profile_state: App::read_profile_state(),
        tor: None,
        tor_context: None,
        tor_protocol: false,
        container_ctx: std::collections::HashMap::new(),
        container_protocol: std::collections::HashSet::new(),
        sweep_gen: 0,
        sweep_origins: std::collections::HashSet::new(),
        #[cfg(not(windows))]
        crashes: Vec::new(),
        ram_check: false,
        pending_update: None,
        video_pick: None,
        video_pending: None,
        crash_report,
        fs_note: None,
        ext_retried: Default::default(),
        strip: None,
        panel_views: std::collections::HashMap::new(),
        panel_open: None,
        hover: None,
        hover_tab: None,
        hover_pos: (0.0, 0.0),
        pending_perm: None,
        popup: None,
        popup_closed: (String::new(), Instant::now()),
        groups: Vec::new(),
        next_group: 1,
        split: None,
        sidebar: None,
        resize_dir: None,
        next_tick: Instant::now() + Duration::from_secs(30),
        closed: Vec::new(),
        suggest_view: None,
        suggestions: Vec::new(),
        remote: Vec::new(),
        suggest_sel: None,
        suggest_typed: String::new(),
        suggest_gen: 0,
        bar: (160.0, 700.0),
        lang,
        info: None,
        info_seq: 0,
        vault,
        pending_pw: None,
        bar_sent: std::cell::Cell::new(0),
        sync_dirty: std::cell::Cell::new(false),
        last_flush: Instant::now(),
        session_dirty: std::cell::Cell::new(false),
        last_session_save: Instant::now(),
        engine_stops: Vec::new(),
        closed_private: Default::default(),
        quiet_focus: false,
        tab_stops: Vec::new(),
        panel_upgraded: Default::default(),
    };
    app.layout();

    // Restaure les onglets de la dernière fois (chargés seulement quand on clique dessus).
    let session = {
        let st = app.store.lock().unwrap();
        if st.settings.restore_session { st.load_session() } else { Session::default() }
    };
    #[cfg(windows)]
    win::list_extensions(&app.toolbar, app.proxy.clone());
    {
        // Filet de sécurité : la fenêtre s'affiche même si la barre d'outils tarde à répondre.
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let _ = p.send_event(UserEvent::WinCmd(1, "show".into()));
        });
    }
    app.groups = session.groups.clone();
    app.next_group = app.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
    // Premier lancement : page de bienvenue.
    let welcome = !app.store.lock().unwrap().settings.welcomed;
    if welcome {
        let mut st = app.store.lock().unwrap();
        st.settings.welcomed = true;
        st.save_settings();
    }
    // Synchronisation au démarrage.
    if !app.store.lock().unwrap().settings.sync_dir.is_empty() {
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let _ = p.send_event(UserEvent::Action("sync:0".into()));
        });
    }
    // Fenêtre privée demandée (clic droit sur l'icône de la barre des tâches) : les liens y vont.
    let (startup_urls, private_urls) = if launch == instance::Launch::Private {
        (Vec::new(), Some(startup_urls))
    } else {
        (startup_urls, None)
    };
    let restored = !welcome && !session.tabs.is_empty();
    if welcome {
        app.open_tab(Some(internal_url("welcome")), false, None);
    } else if session.tabs.is_empty() {
        if startup_urls.is_empty() {
            app.open_tab(None, false, None);
        }
    } else {
        for t in &session.tabs {
            let id = app.add_tab(migrate_url(&t.url), t.title.clone(), false, None);
            if let Some(tab) = app.tab_mut(id) {
                tab.pinned = t.pinned;
                tab.group = t.group;
                tab.container = t.container;
                tab.custom_title = t.custom_title.clone();
                if t.seen > 0 { tab.last_seen = t.seen; }
                tab.resume = t.resume.map(|(p, paused)| (tab.url.clone(), p, paused));
            }
        }
        app.groups.retain(|g| session.tabs.iter().any(|t| t.group == Some(g.id)));
        let id = app.tabs[session.active.min(app.tabs.len() - 1)].id;
        app.select(id);
        // Les autres fenêtres de la dernière fois.
        for w in session.windows {
            app.win_reqs.push(WinReq::Restore(w));
        }
    }
    // Effacement des cookies des sites fermés : les sites de l'historique récent sont vérifiés
    // (au cas où Lynxi aurait été fermé brusquement la dernière fois).
    if app.store.lock().unwrap().settings.cookie_autodelete {
        let origins: Vec<String> = app.store.lock().unwrap().history.iter().rev().take(3000)
            .filter(|v| v.url.starts_with("http"))
            .map(|v| format!("{}://{}", v.url.split("://").next().unwrap_or("https"), adblock::host_of(&v.url)))
            .collect();
        app.sweep_origins.extend(origins);
        app.schedule_sweep();
    }
    // Mises à jour : première vérification 20 s après le démarrage (Windows : installateur).
    if cfg!(windows) && app.store.lock().unwrap().settings.auto_update {
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            update::check(p, false);
        });
    }
    // Listes de filtres du bloqueur : moteur compilé rechargé, listes mises à jour si besoin.
    app.start_filters(false);
    #[cfg(windows)]
    win::watch_clipboard(app.store.clone(), app.proxy.clone());
    #[cfg(windows)]
    win::watch_engine_update(&app.toolbar, app.proxy.clone());
    if old_engine().is_some() {
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(9));
            let _ = p.send_event(UserEvent::WinCmd(1, "engineask".into()));
        });
    }
    // Lynxi s'est fermé à cause d'une erreur la dernière fois : proposer de la signaler.
    if app.crash_report.is_some() {
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            let _ = p.send_event(UserEvent::WinCmd(1, "crashask".into()));
        });
    }
    // Quelques secondes après le démarrage : proposer Lynxi comme navigateur par défaut.
    if !welcome {
        let p = app.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(6));
            let _ = p.send_event(UserEvent::WinCmd(1, "defaultask".into()));
        });
    }
    // « Nouvel onglet » depuis la barre des tâches alors que Lynxi était fermé : la session revient,
    // avec un onglet vide en plus.
    if launch == instance::Launch::Tab && restored && startup_urls.is_empty() {
        app.open_tab(None, false, None);
    }
    // Liens reçus au lancement (Lynxi navigateur par défaut, fichier ouvert avec Lynxi…).
    for u in startup_urls {
        app.open_tab(Some(u), false, None);
    }
    if let Some(urls) = private_urls {
        app.win_reqs.push(WinReq::Urls(urls, true));
    }
    // Clic droit sur l'icône de Lynxi dans la barre des tâches : nouvel onglet, fenêtre, fenêtre privée.
    #[cfg(windows)]
    win::set_jump_list(&app.lang);
    #[cfg(target_os = "macos")]
    mac::set_menu(&app.tr("Quitter Lynxi", &[]), &app.tr("Édition", &[]), &app.tr("Fenêtre", &[]), app.proxy.clone());

    event_loop.run(move |event, target, control_flow| {
        if Instant::now() >= app.next_tick {
            app.next_tick = Instant::now() + Duration::from_secs(30);
            app.for_all_windows(|a| a.sleep_tick());
            // Miniature de l'onglet affiché dans chaque fenêtre (pour l'aperçu au survol).
            app.for_all_windows(|a| a.capture_thumb(a.active));
            // Limiteur de mémoire : on mesure, puis `limit_memory` décharge des onglets si besoin.
            #[cfg(windows)]
            if app.store.lock().unwrap().settings.ram_limit_mb > 0 {
                app.ram_check = true;
                win::process_infos(&app.toolbar, app.proxy.clone());
            }
            app.store.lock().unwrap().save_privacy();
            app.ticks += 1;
            if app.tor.is_some() && !app.any_tab(|t| t.country.is_some()) {
                app.tor = None; // arrête Tor
            }
            // Mises à jour : une vérification par jour (le minuteur passe toutes les 30 s).
            if cfg!(windows) && app.ticks.is_multiple_of(2880) && app.store.lock().unwrap().settings.auto_update {
                update::check(app.proxy.clone(), false);
            }
            if app.ticks.is_multiple_of(20) && !app.store.lock().unwrap().settings.sync_dir.is_empty() {
                app.start_sync(false);
            }
            // Listes de filtres : vérifiées toutes les 2 heures, téléchargées si elles ont plus d'un jour.
            if app.ticks.is_multiple_of(240) {
                app.start_filters(false);
            }
        }
        let exit = match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => false,
            Event::WindowEvent { window_id, event, .. } => app.window_event(window_id, event),
            Event::UserEvent(ev) => app.dispatch(ev),
            // Mac : lien ou fichier ouvert depuis une autre application (Lynxi navigateur par défaut).
            #[cfg(target_os = "macos")]
            Event::Opened { urls } => {
                let urls: Vec<String> = urls.iter().map(|u| u.to_string()).filter(|u| u.starts_with("http") || u.starts_with("file://")).take(50).collect();
                if !urls.is_empty() { app.dispatch(UserEvent::Open(urls, instance::Launch::Default)) } else { false }
            }
            _ => false,
        };
        // Fenêtres demandées pendant l'événement (seule la boucle peut les créer).
        for req in std::mem::take(&mut app.win_reqs) {
            app.open_window(target, req);
        }
        if let Some(key) = app.focus_key.take() {
            app.focus_window(key);
        }
        // Travail regroupé : état des barres d'outils, enregistrement de la session et de l'historique.
        let mut wake = app.next_tick;
        let now = Instant::now();
        if app.sync_dirty.get() || app.others.iter().any(|w| w.sync_dirty.get()) {
            let due = app.last_flush + SYNC_INTERVAL;
            if now >= due {
                app.last_flush = now;
                app.for_all_windows(|a| a.flush_sync());
            } else {
                wake = wake.min(due);
            }
        }
        if app.session_dirty.get() {
            let due = app.last_session_save + SAVE_INTERVAL;
            if now >= due {
                app.save_session_now();
                app.store.lock().unwrap().flush_history();
            } else {
                wake = wake.min(due);
            }
        } else if app.store.lock().unwrap().history_dirty() {
            // L'historique suit le même rythme que la session.
            let due = app.last_session_save + SAVE_INTERVAL;
            if now >= due {
                app.last_session_save = now;
                app.store.lock().unwrap().flush_history();
            } else {
                wake = wake.min(due);
            }
        }
        *control_flow = ControlFlow::WaitUntil(wake);
        if exit {
            #[cfg(windows)]
            win::close_popups();
            #[cfg(target_os = "linux")]
            linux::close_popups();
            // Téléchargements accélérés : mis en pause, ils reprendront au prochain démarrage.
            accel::pause_all();
            video::pause_all();
            app.tor = None; // arrête Tor
            app.save_session_now();
            let mut st = app.store.lock().unwrap();
            st.save_history();
            st.save_privacy();
            if st.settings.clear_on_exit {
                st.clear_history();
                st.clear_finished_downloads();
                fts::delete_files();
            }
            let sync_dir = st.settings.sync_dir.clone();
            drop(st);
            // La session et l'historique sont écrits en arrière-plan : on attend qu'ils soient sur le disque.
            store::flush_writes();
            if !sync_dir.is_empty() && !app.syncing {
                if let Some(pass) = sync::load_pass(&data_dir().join("profil")) {
                    let _ = sync::run(&app.store, &app.vault, &sync_dir, &pass);
                }
            }
            *control_flow = ControlFlow::Exit;
        }
    });
}

#[cfg(windows)]
fn t_view_exists(app: &App, id: u32) -> bool {
    app.tab(id).map(|t| t.view.is_some()).unwrap_or(false)
}

/// Supprime les données des sites (cookies, cache, stockage) en gardant le profil Lynxi.
fn wipe_web_data(dir: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let name = e.file_name();
            // Données de Lynxi à garder (profil, extensions, autres profils).
            // Outils téléchargés, listes de filtres et port de l'instance ouverte : rien de personnel.
            if ["profil", "extensions", "profiles", "profiles.json", "lynxi.lock", "lynxi.port", "tools", "filters", "passwords.key", "webkit-rules"].iter().any(|k| name == *k) {
                continue;
            }
            let p = e.path();
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w, h.max(0.0)).into() }
}

impl App {
    fn tab(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn current(&self) -> Option<&Tab> {
        self.tab(self.active)
    }
    fn index_of(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    fn vertical(&self) -> bool {
        self.store.lock().unwrap().settings.vertical_tabs
    }

    /// Bordure de redimensionnement (aucune en plein écran ou fenêtre agrandie).
    fn border(&self) -> f64 {
        // Sur Mac, macOS s'occupe lui-même des bords de la fenêtre.
        if cfg!(target_os = "macos") || self.fullscreen || self.page_fullscreen || self.host.window.is_maximized() { 0.0 } else { BORDER }
    }

    fn toolbar_height(&self) -> f64 {
        if self.fullscreen || self.page_fullscreen {
            0.0
        } else {
            let bar = self.store.lock().unwrap().settings.bookmarks_bar;
            TABS_H
                + NAV_H
                + if bar { BAR_H } else { 0.0 }
                + if self.info.is_some() { INFO_H } else { 0.0 }
                + if self.find_open { FIND_H } else { 0.0 }
        }
    }

    fn sidebar_width(&self) -> f64 {
        if self.vertical() && !(self.fullscreen || self.page_fullscreen) { SIDEBAR_W } else { 0.0 }
    }

    /// Largeur occupée à droite : barre du panneau + panneau ouvert.
    fn right_width(&self) -> f64 {
        if self.fullscreen || self.page_fullscreen {
            return 0.0;
        }
        let st = self.store.lock().unwrap();
        let strip = if st.settings.panel_bar { STRIP_W } else { 0.0 };
        let panel = if self.panel_open.is_some() { st.settings.panel_width + 1.0 } else { 0.0 };
        strip + panel
    }

    /// Zone des pages : (x, y, largeur, hauteur) en pixels logiques.
    fn content_box(&self) -> (f64, f64, f64, f64) {
        let w = &self.host.window;
        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
        let (b, top, side, right) = (self.border(), self.toolbar_height(), self.sidebar_width(), self.right_width());
        (b + side, top, (size.width - 2.0 * b - side - right).max(100.0), size.height - top - b)
    }

    fn content_rect(&self) -> Rect {
        let (x, y, w, h) = self.content_box();
        rect(x, y, w, h)
    }

    /// Les deux moitiés de l'écran partagé.
    fn split_rects(&self) -> (Rect, Rect) {
        let (x, y, w, h) = self.content_box();
        let half = ((w - 4.0) / 2.0).floor();
        (rect(x, y, half, h), rect(x + half + 4.0, y, w - half - 4.0, h))
    }

    /// Écran partagé affiché (l'onglet actif fait partie de la paire).
    fn split_active(&self) -> Option<(u32, u32)> {
        self.split.filter(|(a, b)| *a == self.active || *b == self.active)
    }

    fn layout(&self) {
        let w = &self.host.window;
        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
        let (b, th, side) = (self.border(), self.toolbar_height(), self.sidebar_width());
        let _ = self.toolbar.set_visible(th > 0.0);
        let _ = self.toolbar.set_bounds(rect(b, 0.0, size.width - 2.0 * b, th));
        if let Some(s) = &self.sidebar {
            let _ = s.set_visible(side > 0.0);
            let _ = s.set_bounds(rect(b, th, side, size.height - th - b));
        }
        // Panneau latéral à droite.
        let (bar, pw) = {
            let st = self.store.lock().unwrap();
            (st.settings.panel_bar && th > 0.0, st.settings.panel_width)
        };
        let strip_x = size.width - b - if bar { STRIP_W } else { 0.0 };
        if let Some(s) = &self.strip {
            let _ = s.set_visible(bar);
            let _ = s.set_bounds(rect(strip_x, th, STRIP_W, size.height - th - b));
        }
        for (pid, v) in &self.panel_views {
            let open = self.panel_open == Some(*pid) && th > 0.0;
            let _ = v.set_visible(open);
            if open {
                let _ = v.set_bounds(rect(strip_x - pw, th, pw, size.height - th - b));
            }
        }
        let content = self.content_rect();
        let split = self.split_active();
        let (left, right) = self.split_rects();
        for t in &self.tabs {
            let Some(v) = &t.view else { continue };
            let r = match split {
                Some((l, _)) if l == t.id => left,
                Some((_, r)) if r == t.id => right,
                _ => content,
            };
            let _ = v.set_bounds(r);
        }
    }

    /// Curseur de redimensionnement quand la souris est sur la bordure de la fenêtre.
    fn update_resize_cursor(&mut self, x: f64, y: f64) {
        let w = &self.host.window;
        let scale = w.scale_factor();
        let size = w.inner_size();
        let b = self.border() * scale;
        let (wd, ht) = (size.width as f64, size.height as f64);
        let dir = if b <= 0.0 {
            None
        } else {
            let (l, r, bot) = (x < b * 2.0, x > wd - b * 2.0, y > ht - b * 2.0);
            match (l, r, bot) {
                (true, _, true) => Some(ResizeDirection::SouthWest),
                (_, true, true) => Some(ResizeDirection::SouthEast),
                (true, _, _) => Some(ResizeDirection::West),
                (_, true, _) => Some(ResizeDirection::East),
                (_, _, true) => Some(ResizeDirection::South),
                _ => None,
            }
        };
        let icon = match dir {
            Some(ResizeDirection::West | ResizeDirection::East) => CursorIcon::EwResize,
            Some(ResizeDirection::South) => CursorIcon::NsResize,
            Some(ResizeDirection::SouthWest) => CursorIcon::NeswResize,
            Some(ResizeDirection::SouthEast) => CursorIcon::NwseResize,
            _ => CursorIcon::Default,
        };
        w.set_cursor_icon(icon);
        self.resize_dir = dir;
    }

    /// Range les onglets : épinglés d'abord, puis chaque groupe d'un seul tenant.
    fn normalize_tabs(&mut self) {
        let mut tabs = std::mem::take(&mut self.tabs);
        let mut out: Vec<Tab> = Vec::with_capacity(tabs.len());
        let mut i = 0;
        while i < tabs.len() {
            if tabs[i].pinned {
                let mut t = tabs.remove(i);
                t.group = None;
                out.push(t);
            } else {
                i += 1;
            }
        }
        while !tabs.is_empty() {
            let t = tabs.remove(0);
            let g = t.group;
            out.push(t);
            if let Some(g) = g {
                let mut j = 0;
                while j < tabs.len() {
                    if tabs[j].group == Some(g) { out.push(tabs.remove(j)); } else { j += 1; }
                }
            }
        }
        self.tabs = out;
        let tabs = &self.tabs;
        self.groups.retain(|g| tabs.iter().any(|t| t.group == Some(g.id)));
    }

    /// Ouvre un onglet. `after` : onglet à côté duquel l'insérer.
    fn open_tab(&mut self, url: Option<String>, private: bool, after: Option<u32>) {
        let id = self.add_tab(url.unwrap_or_else(|| internal_url("newtab")), String::new(), private, after);
        self.select(id);
        self.save_session();
    }

    /// Seules les pages de Lynxi ouvrent d'autres pages de Lynxi : un site n'a pas à afficher les réglages ou les
    /// mots de passe, même par un lien.
    fn may_open(&self, opener: u32, url: &str) -> bool {
        if !pages::own_address(url) {
            return true;
        }
        if opener >= PANEL_BASE {
            return [0, NOTES_PANEL].contains(&(opener - PANEL_BASE));
        }
        self.tab(opener).is_some_and(|t| internal_page(&t.url).is_some_and(|p| p != "pdf"))
    }

    /// Ouvre un lien de l'onglet `opener` dans un nouvel onglet à côté de lui, ou dans une nouvelle fenêtre.
    /// Le nouvel onglet garde ce qui protège celui d'où il vient : privé, conteneur, « autre pays »
    /// (sans Tor, il s'ouvrirait avec la vraie adresse IP).
    fn open_from(&mut self, opener: u32, url: String, window: bool) {
        let (private, country) = match self.tab(opener) {
            Some(t) => (t.private, t.country.clone()),
            // Onglet déjà fermé, dont une petite fenêtre est restée ouverte.
            None => self.closed_private.get(&opener).map_or((false, None), |c| (true, c.clone())),
        };
        let opener = if opener >= PANEL_BASE { self.active } else { opener };
        let id = self.add_tab(url, String::new(), private, Some(opener));
        if let Some(t) = self.tab_mut(id) {
            t.country = country;
        }
        if window {
            self.win_reqs.push(WinReq::Move(id));
        } else {
            self.select(id);
        }
        self.save_session();
    }

    /// Ajoute un onglet sans créer sa webview (elle sera créée quand on l'affichera).
    fn add_tab(&mut self, url: String, title: String, private: bool, after: Option<u32>) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let tab = Tab {
            id, view: None, icon: String::new(), blocked: 0, title, url, private, zoom: 1.0, loading: false,
            hidden_since: Some(Instant::now()), suspended: false, pinned: false, group: None, muted: false, audible: false, pip: false, upgraded: None, thumb: String::new(), country: None,
            // Un onglet ouvert depuis un onglet de conteneur reste dans ce conteneur.
            container: if private { None } else { after.and_then(|a| self.tab(a)).and_then(|t| t.container) },
            custom_title: String::new(), last_seen: store::now(), media: None,
            resume: None, seek_on_load: None, own: false, before: None,
        };
        let pos = after.and_then(|a| self.index_of(a)).map(|i| i + 1).unwrap_or(self.tabs.len());
        self.tabs.insert(pos, tab);
        // Caché tant qu'il n'est pas affiché (voir select).
        if let Ok(mut b) = self.background_tabs.lock() { b.insert(id); }
        id
    }

    /// Adresse à charger vraiment. Une page demandée par Lynxi lui-même (adresse tapée, nouvel onglet, session) peut
    /// partir vers le site avant que `with_navigation_handler` ne l'arrête : le tri se fait donc aussi avant.
    fn vet(&mut self, id: u32, url: String) -> String {
        // PDF d'une session enregistrée : le lecteur a une nouvelle clé à chaque lancement.
        if internal_page(&url) == Some("pdf") {
            return pdfviewer::original(&url).map(|_| url.clone()).or_else(|| pdfviewer::renewed(&url)).unwrap_or(url);
        }
        if threats::blocked_url(&url) {
            self.store.lock().unwrap().record_threat();
            return format!("{}?u={}", internal_url("danger"), pages::percent_encode(&url));
        }
        let Some(rest) = url.strip_prefix("http://").filter(|_| !is_local_host(&url)) else { return url };
        {
            let mut s = self.store.lock().unwrap();
            if !s.settings.https_only || s.http_ok.contains(&adblock::host_of(&url)) {
                return url;
            }
            s.record_upgrade();
        }
        let https = format!("https://{rest}");
        if let Some(u) = self.upgraded_mut(id) {
            *u = Some((url, 1));
        }
        https
    }

    /// Page d'un onglet, ou d'un site du panneau latéral.
    fn view_of(&self, id: u32) -> Option<&WebView> {
        if id >= PANEL_BASE { self.panel_views.get(&(id - PANEL_BASE)) } else { self.tab(id).and_then(|t| t.view.as_ref()) }
    }

    /// Adresse http:// que cette page essaie d'ouvrir en https://, et nombre d'essais.
    fn upgraded_mut(&mut self, id: u32) -> Option<&mut Option<(String, u8)>> {
        if id >= PANEL_BASE {
            return Some(self.panel_upgraded.entry(id).or_default());
        }
        self.tab_mut(id).map(|t| &mut t.upgraded)
    }

    fn create_view(&mut self, id: u32, target: String, private: bool) -> Option<WebView> {
        #[cfg(windows)]
        win::finish_retired(id);
        let target = self.vet(id, target);
        let own = own_view(&target);
        if let Some(t) = self.tab_mut(id) {
            t.own = own;
        }
        let bounds = self.content_rect();
        // Onglet « autre pays » : contexte séparé qui passe par Tor.
        let country = self.tab(id).and_then(|t| t.country.clone());
        let tor_port = if country.is_some() { self.tor.as_ref().map(|t| t.socks_port) } else { None };
        if country.is_some() && tor_port.is_none() {
            return None;
        }
        // Un dossier par lancement de Tor (son port change) : WebView2 refuse deux réglages différents pour un même dossier.
        if let Some(p) = tor_port.filter(|_| self.tor_context.is_none()) {
            self.tor_context = Some(WebContext::new(Some(data_dir().join("tor-web").join(p.to_string()))));
        }
        let args = match tor_port {
            Some(p) => tor::engine_args(&self.engine_args, p),
            None => self.engine_args.clone(),
        };

        // Conteneur : son propre dossier de données (cookies, connexions, cache).
        let container = if tor_port.is_none() && !private { self.tab(id).and_then(|t| t.container) } else { None };
        if let Some(c) = container {
            self.container_ctx
                .entry(c)
                .or_insert_with(|| WebContext::new(Some(data_dir().join("containers").join(c.to_string()))));
        }

        let (p1, p2, p3) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
        #[cfg(not(target_os = "linux"))]
        let p4 = self.proxy.clone();
        #[cfg(windows)]
        let (st4, popup_tor, p5) = (self.store.clone(), tor_port.is_some(), self.proxy.clone());
        #[cfg(not(target_os = "linux"))]
        let background = self.background_tabs.clone();
        let register_protocol = if tor_port.is_some() {
            !cfg!(target_os = "linux") || !std::mem::replace(&mut self.tor_protocol, true)
        } else if let Some(c) = container {
            !cfg!(target_os = "linux") || self.container_protocol.insert(c)
        } else {
            !cfg!(target_os = "linux") || private || !self.context.is_custom_protocol_registered(pages::SCHEME)
        };

        // Sous Linux, un onglet privé utilise son propre contexte éphémère.
        let base = if let (Some(_), Some(ctx)) = (tor_port, self.tor_context.as_mut()) {
            WebViewBuilder::new_with_web_context(ctx)
        } else if let Some(ctx) = container.and_then(|c| self.container_ctx.get_mut(&c)) {
            WebViewBuilder::new_with_web_context(ctx)
        } else if cfg!(target_os = "linux") && private {
            WebViewBuilder::new()
        } else {
            WebViewBuilder::new_with_web_context(&mut self.context)
        };
        // Fond de la couleur du thème : pas de flash blanc pendant le chargement d'une page.
        let (r, g, b) = theme::background(&self.store.lock().unwrap().settings);
        let pw_enabled = self.store.lock().unwrap().settings.passwords;
        let js = |script: String| if measuring_without("scripts") { String::new() } else { script };
        let mut builder = with_engine_options(base, &args)
            .with_bounds(bounds)
            .with_url(&target)
            .with_background_color((r, g, b, 255))
            .with_visible(false)
            .with_focused(!self.quiet_focus)
            .with_incognito(private)
            .with_devtools(true)
            .with_initialization_script(js(self.keys_js.clone()))
            .with_initialization_script(js(pw_js(&self.lang, pw_enabled)))
            .with_initialization_script_for_main_only(js(self.privacy_js.clone()), false)
            .with_navigation_handler({
                let (st, px) = (self.store.clone(), self.proxy.clone());
                let tor = tor_port.is_some();
                // Dernière adresse nettoyée : (adresse, première fois, nombre de fois).
                let cleaned = std::cell::RefCell::new((String::new(), Instant::now(), 0u32));
                move |url| {
                    // Un site et une page protégée de Lynxi ne partagent jamais la même vue : Lynxi vérifie qui le
                    // demande, puis change de vue.
                    if url.starts_with("http") && own_view(&url) != own {
                        let _ = px.send_event(UserEvent::Switch(id, url));
                        return false;
                    }
                    // Site connu pour des virus ou des arnaques : la page d'avertissement à la place.
                    if threats::blocked_url(&url) {
                        let _ = px.send_event(UserEvent::Danger(id, url));
                        return false;
                    }
                    // Liens propres : sans paramètres de pistage, sans page de redirection, sans AMP.
                    if url.contains('?') || url.contains("/amp/") {
                        let clean = st.lock().unwrap().settings.clean_links;
                        if let Some(c) = clean.then(|| cleanurl::clean(&url).or_else(|| cleanurl::de_amp(&url))).flatten() {
                            // Un site qui remet ses paramètres à chaque fois ferait tourner la page en boucle :
                            // après deux essais en 10 secondes, on le laisse faire.
                            let mut last = cleaned.borrow_mut();
                            if last.0 != c || last.1.elapsed() > Duration::from_secs(10) {
                                *last = (c.clone(), Instant::now(), 0);
                            }
                            last.2 += 1;
                            if last.2 <= 2 {
                                let _ = px.send_event(UserEvent::Clean(id, c));
                                return false;
                            }
                        }
                    }
                    // Mode HTTPS uniquement : http:// devient https:// (sauf adresses locales et exceptions).
                    if let Some(rest) = url.strip_prefix("http://") {
                        if !is_local_host(&url) {
                            let host = adblock::host_of(&url);
                            let s = st.lock().unwrap();
                            if s.settings.https_only && !s.http_ok.contains(&host) {
                                drop(s);
                                let _ = px.send_event(UserEvent::Upgrade(id, url.clone(), format!("https://{rest}")));
                                return false;
                            }
                        }
                    }
                    // PDF : lecteur de Lynxi (avec annotations). Jamais dans un onglet « autre pays » :
                    // Lynxi télécharge le PDF lui-même, donc sans passer par Tor (l'adresse IP serait visible).
                    if !tor && pdfviewer::looks_like_pdf(&url) && st.lock().unwrap().settings.pdf_viewer {
                        let _ = px.send_event(UserEvent::Pdf(id, url.clone()));
                        return false;
                    }
                    true
                }
            })
            .with_ipc_handler({
                // Une page ne peut pas déclencher en boucle ce qui ouvre des onglets, des fenêtres ou des boîtes
                // (au plus 8 toutes les 4 secondes) : un vrai clavier ne va pas plus vite.
                let budget = std::cell::Cell::new((Instant::now(), 0u32));
                move |req: wry::http::Request<String>| {
                let body = req.body();
                // Bouton « Télécharger » d'une vidéo, avec la page de cette vidéo (accepté seulement avec le secret).
                let post = body.strip_prefix("key:").and_then(|k| k.strip_prefix(page_key())).and_then(|k| k.strip_prefix("videopost:"));
                let command = if post.is_some() { Some("videodl") } else { page_command(body) };
                if command.is_some_and(|k| HEAVY_KEYS.contains(&k)) {
                    let (since, n) = budget.get();
                    let (since, n) = if since.elapsed() > Duration::from_secs(4) { (Instant::now(), 0) } else { (since, n) };
                    if n >= 8 {
                        return;
                    }
                    budget.set((since, n + 1));
                }
                #[cfg(windows)]
                if let Some(u) = body.strip_prefix("key:").and_then(|k| k.strip_prefix(page_key())).and_then(|k| k.strip_prefix("ctxlink:")) {
                    if u.len() < 8192 {
                        win::set_context_link(id, u);
                    }
                    return;
                }
                if let Some(m) = post {
                    if m.len() < 10_000 {
                        let _ = p1.send_event(UserEvent::Key(id, format!("videopost:{m}")));
                    }
                } else if let Some(prefs) = body.strip_prefix("key:readerprefs:") {
                    let ok = prefs.split_once(':').map(|(t, s)| ["light", "sepia", "dark"].contains(&t) && s.parse::<u32>().is_ok());
                    if ok == Some(true) {
                        let _ = p1.send_event(UserEvent::Key(id, format!("readerprefs:{prefs}")));
                    }
                } else if let Some(k) = command {
                    let _ = p1.send_event(UserEvent::Key(id, k.to_string()));
                } else if let Some(u) = body.strip_prefix("loc:") {
                    if u.len() < 8192 && (u.starts_with("https://") || u.starts_with("http://")) {
                        let _ = p1.send_event(UserEvent::Key(id, format!("loc:{u}")));
                    }
                } else if let Some(m) = body.strip_prefix("pos:") {
                    if m.len() < 9000 {
                        let _ = p1.send_event(UserEvent::Key(id, format!("pos:{m}")));
                    }
                } else if let Some(c) = body.strip_prefix("cos:") {
                    if c.len() < 200_000 {
                        let _ = p1.send_event(UserEvent::Cosmetic(id, c.to_string()));
                    }
                } else if let Some(sel) = body.strip_prefix("pick:") {
                    if sel.len() < 500 {
                        let _ = p1.send_event(UserEvent::Picked(id, sel.to_string()));
                    }
                } else if let Some(m) = body.strip_prefix("media:") {
                    if m.len() < 20_000 {
                        let _ = p1.send_event(UserEvent::Media(id, m.to_string()));
                    }
                } else if let Some(pw) = body.strip_prefix("pw:") {
                    let _ = p1.send_event(UserEvent::Password(id, pw.to_string()));
                } else if let Some(icon) = body.strip_prefix("fav:") {
                    let ok = ((icon.starts_with("https://") || icon.starts_with("http://")) && icon.len() < 2048)
                        || (icon.starts_with("data:image/") && icon.len() < 20_000);
                    if ok {
                        let _ = p1.send_event(UserEvent::Icon(id, icon.to_string()));
                    }
                }
            }})
            .with_on_page_load_handler(move |ev, url| {
                let _ = p2.send_event(UserEvent::Load(id, matches!(ev, PageLoadEvent::Started), url));
            })
            .with_document_title_changed_handler(move |title| {
                let _ = p3.send_event(UserEvent::Title(id, title));
            });
        // Sous Linux, linux.rs s'en charge : wry n'y dit pas si la page voulait une petite fenêtre.
        #[cfg(not(target_os = "linux"))]
        {
            builder = builder.with_new_window_req_handler(move |url, features| {
                    // Refusée ou ouverte dans un onglet : la vue doit redemander ses requêtes (voir win::watch_again).
                    #[cfg(windows)]
                    let _again = OnDrop(|| {
                        let _ = p5.send_event(UserEvent::PopupClosed(id, false));
                    });
                    // Onglet caché : refusé (pas de popup ni d'onglet ouvert « dans le dos » de l'utilisateur).
                    if background.lock().map(|b| b.contains(&id)).unwrap_or(false) {
                        return wry::NewWindowResponse::Deny;
                    }
                    // Une vraie fenêtre popup (window.open avec une taille), comme « Se connecter avec Google » :
                    // elle doit rester liée à la page qui l'ouvre (window.opener), sinon elle reste grise.
                    // Vers une régie de pub, elle passe par le contrôle des nouveaux onglets (bloquée ou non).
                    if features.size.is_some()
                        && (url.starts_with("https://") || url.is_empty() || url == "about:blank" || (url.starts_with("http://") && is_local_host(&url)))
                        && !adblock::is_blocked(&adblock::host_of(&url))
                        && !threats::blocked_url(&url)
                    {
                        // Sous Windows, la petite fenêtre a les mêmes protections qu'un onglet (sites dangereux,
                        // bloqueur, programmes téléchargés) ; celle de WebView2 n'en aurait aucune.
                        #[cfg(windows)]
                        return match win::popup(&url, id, features, private, popup_tor, st4.clone(), p4.clone()) {
                            Some(webview) => wry::NewWindowResponse::Create { webview },
                            None => {
                                let _ = p4.send_event(UserEvent::NewTab(id, url));
                                wry::NewWindowResponse::Deny
                            }
                        };
                        #[cfg(not(windows))]
                        return wry::NewWindowResponse::Allow;
                    }
                    let _ = p4.send_event(UserEvent::NewTab(id, url));
                    wry::NewWindowResponse::Deny
                });
        }

        // Mac : sans ce réglage, wry accorderait la caméra et le micro à tous les sites sans rien demander.
        // « Default » : macOS demande à l'utilisateur, en nommant le site.
        #[cfg(target_os = "macos")]
        {
            use wry::WebViewBuilderExtDarwin;
            let p = self.proxy.clone();
            builder = builder.with_on_web_content_process_terminate_handler(move || {
                let _ = p.send_event(UserEvent::PageCrashed(id));
            });
            let hidden = self.background_tabs.clone();
            builder = builder.with_permission_handler(move |_| {
                if hidden.lock().map(|b| b.contains(&id)).unwrap_or(true) { wry::PermissionResponse::Deny } else { wry::PermissionResponse::Default }
            });
        }

        if register_protocol {
            // Hors Windows (essais), toutes les vues d'un contexte partagent les mêmes pages.
            let full = own || !cfg!(windows);
            let sync = pages::handler(full, self.store.clone(), self.vault.clone(), self.token.clone(), self.shared_proxy.clone());
            builder = builder
                .with_custom_protocol(pages::SCHEME.into(), sync)
                .with_asynchronous_custom_protocol(pages::PDF_SCHEME.into(), pages::pdf_handler());
        }

        // Mac : téléchargements sans progression détaillée. Linux : voir linux.rs.
        #[cfg(target_os = "macos")]
        {
            let (s1, s2, px) = (self.store.clone(), self.store.clone(), self.proxy.clone());
            let px2 = self.proxy.clone();
            let ids = Arc::new(Mutex::new(std::collections::HashMap::<String, u32>::new()));
            let ids2 = ids.clone();
            builder = builder
                .with_download_started_handler(move |url, path| {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let dir = video::downloads_dir();
                    let _ = std::fs::create_dir_all(&dir);
                    *path = native::free_path(&dir, &name);
                    let id = s1.lock().unwrap().start_download(url.clone(), path.display().to_string(), 0, private, tor_port.is_some());
                    ids.lock().unwrap().insert(url, id);
                    let _ = px.send_event(UserEvent::Downloads);
                    true
                })
                .with_download_completed_handler(move |url, path, ok| {
                    if let Some(id) = ids2.lock().unwrap().remove(&url) {
                        let p = path.map(|p| p.display().to_string());
                        s2.lock().unwrap().finish_download(id, if ok { "done" } else { "failed" }, p);
                        let _ = px2.send_event(UserEvent::Downloads);
                    }
                });
        }

        // Page protégée : son propre profil du moteur, où aucune extension n'est installée.
        #[cfg(windows)]
        if own {
            use wry::WebViewBuilderExtWindows;
            builder = builder.with_profile_name("lynxi-pages");
        }

        // Bouton « Télécharger » au survol des vidéos (jamais dans les onglets « autre pays » : Tor).
        if tor_port.is_none() {
            builder = builder.with_initialization_script(js(video_btn_js(&self.lang)));
        }
        // Mac : un conteneur a ses propres données ; un onglet « autre pays » n'en garde aucune.
        #[cfg(target_os = "macos")]
        {
            use wry::WebViewBuilderExtDarwin;
            if tor_port.is_some() {
                builder = builder.with_incognito(true);
            } else if let Some(id) = container.and_then(|c| mac::store_id(Some(c))) {
                builder = builder.with_data_store_identifier(id);
            }
        }
        // WebRTC ne passe pas par Tor : il montrerait la vraie adresse. (Sous Windows : option du moteur.)
        #[cfg(not(windows))]
        if tor_port.is_some() {
            builder = builder.with_initialization_script(NO_WEBRTC_JS);
        }
        #[cfg(not(windows))]
        if let Some(p) = tor_port {
            builder = builder.with_proxy_config(wry::ProxyConfig::Socks5(wry::ProxyEndpoint { host: "127.0.0.1".into(), port: p.to_string() }));
        }
        let view = match self.host.build(builder) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("impossible de créer l'onglet : {e}");
                return None;
            }
        };

        #[cfg(target_os = "linux")]
        linux::setup(&view, id, private, tor_port.is_some(), self.proxy.clone(), self.store.clone());
        #[cfg(target_os = "macos")]
        mac::apply_rules(&view, self.store.lock().unwrap().settings.adblock);
        #[cfg(not(windows))]
        if self.tab(id).map(|t| t.muted).unwrap_or(false) {
            native::set_muted(&view, true);
        }
        #[cfg(windows)]
        {
            let _ = win::setup(&view, id, private, tor_port.is_some(), self.proxy.clone(), self.store.clone());
            let gone = (country.is_some() || container.is_some()).then(|| (self.proxy.clone(), UserEvent::TabEngineGone(id)));
            win::watch_engine(&view, format!("onglet {id}"), gone);
            win::hide_webview_brand(&view);
            if self.tab(id).map(|t| t.muted).unwrap_or(false) {
                win::set_muted(&view, true);
            }
            // Autre pays : l'heure du pays choisi, pour que les sites ne voient pas de décalage.
            if let Some(c) = country.as_deref().and_then(tor::country) {
                win::set_timezone(&view, c.2);
            }
        }
        Some(view)
    }

    fn select(&mut self, id: u32) {
        if self.tab(id).is_none() {
            return;
        }
        self.hide_hover();
        self.close_popup();
        self.close_suggest();
        // La page qu'on quitte était en plein écran (vidéo) : sinon la fenêtre y resterait, sans barre d'onglets.
        if self.page_fullscreen && id != self.active {
            if let Some(v) = self.current().and_then(|t| t.view.as_ref()) {
                let _ = v.evaluate_script("document.fullscreenElement && document.exitFullscreen()");
            }
            self.page_fullscreen = false;
            self.fs_note = None;
            self.set_fullscreen(self.fullscreen);
        }
        // Demande d'autorisation de la page qu'on quitte : refusée, elle ne doit pas rester au-dessus d'un autre site.
        if self.pending_perm.as_ref().is_some_and(|p| p.tab != id) {
            self.close_info();
        }
        self.active = id;
        // Onglet restauré : on crée sa webview maintenant.
        if let Some((url, private)) = self.tab(id).filter(|t| t.view.is_none()).map(|t| (t.url.clone(), t.private)) {
            let view = self.create_view(id, url, private);
            if let Some(t) = self.tab_mut(id) {
                t.loading = view.is_some();
                t.view = view;
                t.seek_on_load = t.resume.as_ref().filter(|r| r.0 == t.url && t.view.is_some()).map(|r| (r.1, r.2));
            }
        }
        // Écran partagé : l'onglet partenaire doit exister aussi.
        if let Some((a, b)) = self.split.filter(|(a, b)| *a == id || *b == id) {
            let other = if a == id { b } else { a };
            if let Some((url, private)) = self.tab(other).filter(|t| t.view.is_none()).map(|t| (t.url.clone(), t.private)) {
                let view = self.create_view(other, url, private);
                if let Some(t) = self.tab_mut(other) { t.view = view; }
            }
        }
        let pair = self.split.filter(|(a, b)| *a == id || *b == id);
        self.layout();
        let popout = self.store.lock().unwrap().settings.video_popout;
        for t in &mut self.tabs {
            let visible = t.id == id || pair.map(|(a, b)| t.id == a || t.id == b).unwrap_or(false);
            // Vidéo flottante : la vidéo de l'onglet qu'on quitte passe dans une petite fenêtre,
            // et revient dans la page quand on retourne sur l'onglet.
            if popout {
                if let Some(v) = &t.view {
                    if !visible && t.hidden_since.is_none() {
                        #[cfg(windows)]
                        win::auto_pip(v);
                        #[cfg(not(windows))]
                        let _ = v.evaluate_script("window.__rfAutoPip && window.__rfAutoPip()");
                    } else if visible && t.pip {
                        let _ = v.evaluate_script("window.__rfAutoBack && window.__rfAutoBack()");
                    }
                }
            }
            if let Some(v) = &t.view { let _ = v.set_visible(visible); }
            if visible || t.hidden_since.is_none() {
                t.last_seen = store::now();
            }
            if visible {
                t.hidden_since = None;
                t.suspended = false; // WebView2 réveille l'onglet quand il redevient visible
            } else if t.hidden_since.is_none() {
                t.hidden_since = Some(Instant::now());
            }
            if let Ok(mut b) = self.background_tabs.lock() {
                if visible { b.remove(&t.id); } else { b.insert(t.id); }
            }
            #[cfg(windows)]
            if let Some(v) = &t.view { win::set_background(v, !visible); }
        }
        let is_new = self.current().map(|t| internal_page(&t.url) == Some("newtab")).unwrap_or(false);
        if let Some(t) = self.current().filter(|_| !self.quiet_focus) {
            if let Some(v) = &t.view { let _ = v.focus(); }
        }
        if is_new && !self.quiet_focus {
            let _ = self.toolbar.focus();
            let _ = self.toolbar.evaluate_script("focusUrl()");
        }
        self.update_title();
        self.sync();
    }

    /// Ferme un onglet. Renvoie true s'il n'en reste plus (le navigateur se ferme).
    /// Onglet du profil principal (ni privé, ni conteneur, ni autre pays) : concerné par l'effacement des cookies.
    fn main_profile(t: &Tab) -> bool {
        !t.private && t.container.is_none() && t.country.is_none()
    }

    /// Demande un effacement des cookies des sites fermés, dans 15 s (repoussé à chaque nouvelle demande).
    fn schedule_sweep(&mut self) {
        if !cfg!(windows) || !self.store.lock().unwrap().settings.cookie_autodelete {
            return;
        }
        self.sweep_gen += 1;
        let (g, p) = (self.sweep_gen, self.proxy.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(15));
            let _ = p.send_event(UserEvent::Action(format!("cookiesweep:{g}")));
        });
    }

    /// Efface les cookies et données des sites sans onglet ouvert (sauf les sites gardés).
    fn sweep_cookies(&mut self) {
        let mut keep: std::collections::HashSet<String> = {
            let st = self.store.lock().unwrap();
            if !st.settings.cookie_autodelete {
                return;
            }
            // Sites gardés, et sites du panneau latéral (ils restent ouverts à côté : WhatsApp, Discord…).
            st.settings
                .cookie_keep
                .iter()
                .map(|k| adblock::base_domain(k).to_string())
                .chain(st.settings.panels.iter().map(|p| adblock::base_domain(&adblock::host_of(&p.url)).to_string()))
                .collect()
        };
        let open = self.tabs.iter().chain(self.others.iter().flat_map(|w| w.tabs.iter()));
        for t in open.filter(|t| Self::main_profile(t) && t.url.starts_with("http")) {
            keep.insert(adblock::base_domain(&adblock::host_of(&t.url)).to_string());
        }
        let origins: Vec<String> = self
            .sweep_origins
            .iter()
            .filter(|o| !keep.contains(adblock::base_domain(&adblock::host_of(o))))
            .cloned()
            .collect();
        for o in &origins {
            self.sweep_origins.remove(o);
        }
        #[cfg(windows)]
        win::sweep_site_data(&self.toolbar, keep, origins);
        #[cfg(not(windows))]
        let _ = (keep, origins);
    }

    fn close_tab(&mut self, id: u32) -> bool {
        let Some(i) = self.index_of(id) else { return false };
        if self.split.map(|(a, b)| a == id || b == id).unwrap_or(false) {
            self.split = None;
        }
        let mut tab = self.tabs.remove(i);
        adblock::reset_count(id);
        if let Ok(mut b) = self.background_tabs.lock() { b.remove(&id); }
        video::forget_media(id);
        crash::tab_closed();
        if Self::main_profile(&tab) && tab.url.starts_with("http") {
            self.schedule_sweep();
        }
        if !tab.private && !tab.url.is_empty() && internal_page(&tab.url) != Some("newtab") {
            self.closed.push((tab.url.clone(), tab.title.clone(), i, tab.container));
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        if tab.private {
            self.closed_private.insert(id, tab.country.clone());
        }
        tab.close_view();
        drop(tab);
        if self.tabs.is_empty() {
            return true;
        }
        self.save_session();
        if self.active == id {
            let next = self.tabs[i.min(self.tabs.len() - 1)].id;
            self.select(next);
        } else {
            self.sync();
        }
        false
    }

    fn update_title(&self) {
        // Profil autre que celui de base : son nom apparaît dans le titre (barre des tâches).
        let app = match self.profile_name() {
            Some(n) => format!("Lynxi ({n})"),
            None => "Lynxi".into(),
        };
        let title = match self.current() {
            Some(t) if !t.title.trim().is_empty() => format!("{} — {app}", t.title),
            _ => app,
        };
        self.host.window.set_title(&title);
    }

    /// Profil ouvert, pour le bouton de la barre d'outils (relu quand les profils changent).
    fn read_profile_state() -> serde_json::Value {
        let list = profiles::list(&base_dir());
        let me = list.iter().find(|p| p.id == profiles::current()).cloned();
        json!({ "count": list.len(), "name": me.as_ref().map(|p| p.name.clone()), "color": me.map(|p| p.color) })
    }

    /// Nom du profil ouvert, s'il y en a plusieurs.
    fn profile_name(&self) -> Option<String> {
        if profiles::current() == profiles::DEFAULT {
            return None;
        }
        profiles::list(&base_dir()).into_iter().find(|p| p.id == profiles::current()).map(|p| p.name)
    }

    /// Menu du bouton de profil : changer de profil, gérer les profils.
    fn profile_menu(&mut self, arg: &str) {
        let args: Vec<&str> = std::iter::once("0").chain(arg.split(',')).collect();
        let mut items = Vec::new();
        for p in profiles::list(&base_dir()) {
            let me = p.id == profiles::current();
            let name = if p.id == profiles::DEFAULT && p.name == "Personnel" { self.tr("Personnel", &[]) } else { p.name.clone() };
            let label = if me { format!("{name} ✓") } else { name };
            items.push(json!({ "label": label, "cmd": if me { "popupclose".to_string() } else { format!("profileopen:{}", p.id) }, "dot": p.color }));
        }
        items.push(json!({ "sep": true }));
        items.push(json!({ "label": self.tr("Gérer les profils", &[]), "cmd": "profiles" }));
        let (x, y) = self.popup_pos(&args);
        self.open_ctx("profmenu", json!(items), x - 250.0, y);
    }

    /// Demande l'envoi de l'état complet à la barre d'outils. L'envoi est regroupé à la fin de
    /// l'événement (et au plus ~40 fois par seconde) : une page qui charge des dizaines de pubs
    /// bloquées, ou un téléchargement qui avance, ne redessine plus la barre à chaque fois.
    fn sync(&self) {
        self.sync_dirty.set(true);
    }

    /// Envoie l'état à la barre d'outils (et aux onglets verticaux) si elle l'attend.
    fn flush_sync(&self) {
        if !self.sync_dirty.replace(false) {
            return;
        }
        let state = self.state_json();
        let _ = self.toolbar.evaluate_script(&format!("render({state})"));
        if let Some(s) = &self.sidebar {
            let _ = s.evaluate_script(&format!("window.render && render({state})"));
        }
    }

    fn state_json(&self) -> serde_json::Value {
        let st = self.store.lock().unwrap();
        let ctr = |c: Option<u32>| {
            c.and_then(|c| st.settings.containers.iter().find(|x| x.id == c))
                .map(|x| json!({ "name": i18n::tr(&self.lang, &x.name, &[]), "color": x.color }))
        };
        let tabs: Vec<_> = self
            .tabs
            .iter()
            .map(|t| {
                let title = if !t.custom_title.is_empty() {
                    t.custom_title.clone()
                } else if !t.title.trim().is_empty() {
                    t.title.clone()
                } else if internal_page(&t.url) == Some("newtab") || t.url.is_empty() {
                    "Nouvel onglet".into()
                } else if internal_page(&t.url) == Some("country") {
                    "Autre pays".into()
                } else {
                    display_url(&t.url)
                };
                let icon = if t.private { String::new() } else { t.icon.clone() };
                json!({ "id": t.id, "title": title, "private": t.private && t.country.is_none(), "loading": t.loading, "icon": icon,
                        "pinned": t.pinned, "group": t.group, "muted": t.muted, "audible": t.audible,
                        "web": t.url.starts_with("http"),
                        "split": self.split.map(|(a, b)| a == t.id || b == t.id).unwrap_or(false),
                        "country": t.country.as_deref().and_then(tor::country).map(|c| tor::flag(c.0)),
                        "ctr": ctr(t.container) })
            })
            .collect();
        let cur = self.current();
        let url = cur.map(|t| t.url.clone()).unwrap_or_default();
        let web = url.starts_with("http") && internal_page(&url).is_none();
        let (dl_count, dl_progress) = st.download_summary();
        let profile = self.profile_state.clone();
        let state = json!({
            "tabs": tabs,
            "active": self.active,
            "url": display_url(&url),
            "web": web,
            "star": web && st.is_bookmarked(&url),
            "reading": web && st.in_reading(&url),
            "zoom": cur.map(|t| t.zoom).unwrap_or(1.0),
            "private": cur.map(|t| t.private && t.country.is_none()).unwrap_or(false),
            "country": cur.and_then(|t| t.country.as_deref()).and_then(tor::country).map(|c| json!({ "code": c.0, "name": i18n::tr(&self.lang, c.1, &[]), "flag": tor::flag(c.0) })),
            "loading": cur.map(|t| t.loading).unwrap_or(false),
            "ctr": ctr(cur.and_then(|t| t.container)),
            "engine": st.settings.engine,
            "find": self.find_open,
            "dl": { "count": dl_count, "progress": dl_progress },
            "blocked": cur.map(|t| t.blocked).unwrap_or(0),
            "adblock": st.settings.adblock,
            "shield": web && st.adblock_on(&adblock::host_of(&url)),
            "barOn": st.settings.bookmarks_bar,
            "barIcons": st.settings.bar_icons_only,
            "groups": self.groups.iter().map(|g| json!({
                "id": g.id, "name": g.name, "collapsed": g.collapsed,
                "color": GROUP_COLORS.iter().find(|c| c.0 == g.color).map(|c| c.1).unwrap_or("#8e8c86"),
            })).collect::<Vec<_>>(),
            "vertical": st.settings.vertical_tabs,
            // Contrôle du son : un onglet joue (son ou lecteur en marche).
            "media": self.tabs.iter().any(|t| t.audible || t.media.as_ref().map(|m| m["p"].as_bool() == Some(true)).unwrap_or(false)),
            "exts": st.ext_loaded.iter().filter(|e| e.2).count(),
            "profile": profile,
            "maximized": self.host.window.is_maximized(),
            "fullscreen": self.fullscreen || self.page_fullscreen,
            "info": self.info.as_ref().map(|i| json!({
                "text": i.text,
                "buttons": i.buttons.iter().map(|(l, c, p)| json!({ "label": l, "cmd": c, "primary": p })).collect::<Vec<_>>(),
            })),
        });
        // La liste de la barre de favoris n'est envoyée que lorsqu'elle a changé.
        let mut state = state;
        if st.settings.bookmarks_bar && self.bar_sent.get() != st.bookmarks_version {
            self.bar_sent.set(st.bookmarks_version);
            state["bar"] = json!(st.bookmarks.iter().take(60).map(|b| json!({ "url": b.url, "title": b.title, "icon": b.icon })).collect::<Vec<_>>());
        }
        state
    }

    fn refresh_downloads_pages(&self) {
        for t in &self.tabs {
            if internal_page(&t.url) == Some("downloads") {
                if let Some(v) = &t.view { let _ = v.evaluate_script("window.__refresh && window.__refresh()"); }
            }
        }
    }

    /// Ouvre une page interne : réutilise un onglet qui l'affiche déjà, sinon l'onglet vide, sinon un nouveau.
    fn open_internal(&mut self, page: &str) {
        if let Some(id) = self.tabs.iter().find(|t| internal_page(&t.url) == Some(page)).map(|t| t.id) {
            self.select(id);
            if page == "downloads" {
                self.refresh_downloads_pages();
            }
            return;
        }
        let url = internal_url(page);
        match self.current() {
            Some(t) if internal_page(&t.url) == Some("newtab") => self.go(self.active, &url),
            _ => self.open_tab(Some(url), false, Some(self.active)),
        }
    }

    fn set_zoom(&mut self, mode: &str) {
        let Some(t) = self.tab_mut(self.active) else { return };
        let i = ZOOM_STEPS.iter().position(|z| (*z - t.zoom).abs() < 0.01).unwrap_or(5);
        t.zoom = match mode {
            "in" => ZOOM_STEPS[(i + 1).min(ZOOM_STEPS.len() - 1)],
            "out" => ZOOM_STEPS[i.saturating_sub(1)],
            _ => 1.0,
        };
        if let Some(v) = &t.view { let _ = v.zoom(t.zoom); }
        let pct = (t.zoom * 100.0).round();
        // Le zoom est retenu pour ce site.
        let (host, zoom, private) = (adblock::host_of(&t.url), t.zoom, t.private);
        if !private && !host.is_empty() {
            let mut st = self.store.lock().unwrap();
            if (zoom - 1.0).abs() < 0.001 {
                st.settings.site_zoom.remove(&host);
            } else {
                st.settings.site_zoom.insert(host, zoom);
            }
            st.save_settings();
        }
        if let Some(m) = self.popup.as_ref().filter(|p| p.kind == "menu") {
            let _ = m.view.evaluate_script(&format!("setZoom({pct})"));
        }
        self.sync();
    }

    /// Affiche un message dans la barre d'information. `ttl` : fermeture automatique (secondes).
    fn show_info(&mut self, text: String, buttons: Vec<(String, String, bool)>, ttl: Option<u64>) {
        let key = self.key;
        self.answer_perm(None);
        #[cfg(windows)]
        win::cancel_shown_risky();
        #[cfg(target_os = "linux")]
        linux::cancel_shown_risky();
        self.info_seq += 1;
        let id = self.info_seq;
        self.info = Some(Info { id, text, buttons });
        if let Some(secs) = ttl {
            let p = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(secs));
                let _ = p.send_event(UserEvent::WinCmd(key, format!("infoexpire:{id}")));
            });
        }
        self.layout();
        self.sync();
    }

    /// Répond à l'autorisation en attente (None : refus sans mémoriser).
    fn answer_perm(&mut self, allow: Option<bool>) {
        let Some(PendingPerm { req, origin, kind, private, .. }) = self.pending_perm.take() else { return };
        #[cfg(windows)]
        win::answer_permission(req, allow.unwrap_or(false));
        #[cfg(target_os = "linux")]
        linux::answer_permission(req, allow.unwrap_or(false));
        #[cfg(target_os = "macos")]
        let _ = req;
        // Onglet privé ou « autre pays » : le choix vaut pour cette fois, rien n'est enregistré
        // (sinon la liste des sites autorisés garderait une trace de la navigation privée).
        if allow.is_some() && !private {
            self.store.lock().unwrap().set_perm(&origin, &kind, allow);
        }
    }

    fn close_info(&mut self) {
        self.answer_perm(None);
        #[cfg(windows)]
        win::cancel_shown_risky();
        #[cfg(target_os = "linux")]
        linux::cancel_shown_risky();
        if self.info.take().is_some() {
            self.layout();
            self.sync();
        }
    }

    /// Formulaire de connexion : remplissage automatique ou proposition d'enregistrement.
    fn password_event(&mut self, id: u32, msg: &str) {
        let Some(t) = self.tab(id) else { return };
        let Some(Ok(url)) = t.view.as_ref().map(|v| v.url()) else { return };
        let Some(origin) = origin_of(&url).filter(|o| !pages::own_address(o)) else { return };
        let private = t.private;
        let (enabled, never) = {
            let st = self.store.lock().unwrap();
            (st.settings.passwords, st.settings.pw_never.contains(&origin))
        };
        if !enabled {
            return;
        }
        if let Some(key) = msg.strip_prefix("ask:") {
            if key != pw_key() {
                return;
            }
            // Jamais de remplissage automatique sur une page non chiffrée (http://) : n'importe qui sur
            // le réseau (Wi-Fi public…) pourrait modifier la page et récupérer le mot de passe.
            let host = adblock::host_of(&origin);
            let loopback = host == "localhost" || host.ends_with(".localhost") || host.starts_with("127.") || host.trim_start_matches('[') == "::1";
            if origin.starts_with("http://") && !loopback {
                return;
            }
            let login = self.vault.lock().unwrap().for_origin(&origin).first().map(|l| (l.id, l.username.clone(), l.password.clone()));
            if let (Some((lid, u, p)), Some(Some(v))) = (login, self.tab(id).map(|t| t.view.as_ref())) {
                let _ = v.evaluate_script(&only_on(&origin, &format!("window.__rfFill && __rfFill({}, {})", js_str(&u), js_str(&p))));
                self.vault.lock().unwrap().touch(lid);
            }
            return;
        }
        // Code 2FA : celui du compte de ce site (ou du même domaine) qui a une clé de validation.
        if let Some(key) = msg.strip_prefix("otp:") {
            if key != pw_key() || !origin.starts_with("https://") {
                return;
            }
            let host = adblock::host_of(&origin);
            let code = {
                let v = self.vault.lock().unwrap();
                let mut list: Vec<_> = v.logins.iter().filter(|l| !l.totp.is_empty() && adblock::same_owner(&adblock::host_of(&l.origin), &host)).collect();
                list.sort_by_key(|l| (l.origin != origin, std::cmp::Reverse(l.used)));
                list.first().and_then(|l| totp::now(&l.totp)).map(|c| c.0)
            };
            if let (Some(code), Some(Some(v))) = (code, self.tab(id).map(|t| t.view.as_ref())) {
                let _ = v.evaluate_script(&only_on(&origin, &format!("window.__rfOtp && __rfOtp({})", js_str(&code))));
            }
            return;
        }
        // Avec le secret aussi : une page ne peut pas proposer d'enregistrer (ou de remplacer) un mot de passe.
        let Some(json) = msg.strip_prefix("save:").and_then(|m| m.strip_prefix(pw_key())).and_then(|m| m.strip_prefix(':')) else { return };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return };
        let user = v["u"].as_str().unwrap_or("").trim().to_string();
        let pass = v["p"].as_str().unwrap_or("").to_string();
        if pass.is_empty() || private || never || pass.len() > 2000 || user.len() > 500 {
            return;
        }
        let host = shown_host(&adblock::host_of(&origin));
        let existing = self.vault.lock().unwrap().find(&origin, &user).map(|l| l.password.clone());
        let text = match existing {
            Some(p) if p == pass => return,
            Some(_) => self.tr("Mettre à jour le mot de passe de {0} sur {1} ?", &[&user, &host]),
            None if user.is_empty() => self.tr("Enregistrer le mot de passe pour {0} ?", &[&host]),
            None => self.tr("Enregistrer le mot de passe de {0} pour {1} ?", &[&user, &host]),
        };
        let update = existing.is_some();
        self.pending_pw = Some((origin, user, pass));
        let mut buttons = vec![(self.tr(if update { "Mettre à jour" } else { "Enregistrer" }, &[]), "pwsave".to_string(), true)];
        if !update {
            buttons.push((self.tr("Jamais pour ce site", &[]), "pwnever".to_string(), false));
        }
        buttons.push((self.tr("Non", &[]), "infoclose".to_string(), false));
        self.show_info(text, buttons, None);
    }

    /// Ouvre ou ferme le mode lecture sur l'onglet actif.
    fn toggle_reader(&mut self) {
        self.run_reader(self.active, "toggle");
    }

    /// Mode lecture dans l'onglet `id` : "toggle" (ouvrir ou fermer), "speak" (ouvrir et lire à
    /// voix haute) ou "auto" (site toujours en mode lecture : ouvrir sans message si impossible).
    fn run_reader(&mut self, id: u32, mode: &str) {
        let Some(Some(v)) = self.tab(id).map(|t| t.view.as_ref()) else { return };
        let (rt, size, accent) = {
            let st = self.store.lock().unwrap();
            let rt = if st.settings.reader_theme.is_empty() {
                if theme::is_light(&st.settings) { "light".to_string() } else { "dark".to_string() }
            } else {
                st.settings.reader_theme.clone()
            };
            (rt, st.settings.reader_size, &theme::accent_hex(&st.settings, true))
        };
        let opts = json!({
            "theme": rt, "size": size, "accent": accent,
            "labels": {
                "light": self.tr("Clair", &[]), "sepia": self.tr("Sépia", &[]), "dark": self.tr("Sombre", &[]),
                "smaller": self.tr("Texte plus petit", &[]), "bigger": self.tr("Texte plus grand", &[]),
                "close": self.tr("Fermer (Échap)", &[]), "minutes": self.tr("{0} min de lecture", &[]),
                "speak": self.tr("Lire à voix haute", &[]), "stop": self.tr("Arrêter la lecture", &[]),
            },
            "speak": mode == "speak", "auto": mode == "auto",
        });
        let js = format!("{READABILITY_JS}\n;{READER_JS}({opts})");
        let p = self.proxy.clone();
        let _ = v.evaluate_script_with_callback(&js, move |r| {
            let _ = p.send_event(UserEvent::Reader(r));
        });
    }

    fn tr(&self, fr: &str, args: &[&str]) -> String {
        i18n::tr(&self.lang, fr, args)
    }

    /// Enregistre les onglets ouverts (hors onglets privés) pour la prochaine fois.
    /// Demande l'enregistrement de la session (fait au plus toutes les 2 s, et à la fermeture) :
    /// un site qui change de titre sans arrêt n'écrit plus sur le disque à chaque fois.
    /// Garde le texte de la page dans l'index de recherche de l'historique (profil principal seulement).
    fn index_page(&self, id: u32, url: &str) {
        let Some(t) = self.tab(id) else { return };
        if !Self::main_profile(t) {
            return;
        }
        let Some(v) = &t.view else { return };
        let url = url.to_string();
        let _ = v.evaluate_script_with_callback(fts::TEXT_JS, move |r| {
            let v: serde_json::Value = serde_json::from_str(&r).unwrap_or_default();
            fts::add(&url, v["t"].as_str().unwrap_or(""), v["b"].as_str().unwrap_or(""));
        });
    }

    /// Bouton panique pour cette fenêtre : tout se tait et la fenêtre est réduite (`on`), ou le son revient.
    fn panic_window(&mut self, on: bool) {
        for t in &self.tabs {
            let Some(v) = &t.view else { continue };
            #[cfg(windows)]
            win::set_muted(v, on || t.muted);
            #[cfg(not(windows))]
            native::set_muted(v, on || t.muted);
            if on {
                let _ = v.evaluate_script("window.__lxMedia && window.__lxMedia('pause')");
            }
        }
        if on {
            self.close_popup();
            self.host.window.set_minimized(true);
        }
    }

    /// Charge (ou recharge) les listes de filtres du bloqueur en arrière-plan.
    /// `force` : retélécharger les listes même si elles ont moins d'un jour.
    fn start_filters(&self, force: bool) {
        self.start_threats();
        let (on, lists, user) = {
            let st = self.store.lock().unwrap();
            (st.settings.adblock, st.settings.filter_lists.clone(), st.settings.user_filters.clone())
        };
        #[cfg(not(windows))]
        let cookies = self.store.lock().unwrap().settings.block_third_party_cookies;
        if !on || (lists.is_empty() && user.trim().is_empty()) {
            filters::clear();
            #[cfg(not(windows))]
            {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    let _ = p.send_event(UserEvent::Rules(rules::build(&filters::dir(), &[], on, cookies)));
                });
            }
            return;
        }
        let (lang, p) = (self.lang.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            #[cfg(not(windows))]
            let (l2, u2, g2) = (lists.clone(), user.clone(), lang.clone());
            // Premier lancement : les domaines de pub sont dans Lynxi, inutile d'attendre les listes à télécharger.
            #[cfg(not(windows))]
            if rules::last(&filters::dir(), true).len() < 3 {
                let _ = p.send_event(UserEvent::Rules(rules::build(&filters::dir(), &[], true, cookies)));
            }
            filters::refresh(lists, user, lang, force);
            #[cfg(not(windows))]
            let _ = p.send_event(UserEvent::Rules(rules::build(&filters::dir(), &filters::texts(&l2, &u2, &g2), true, cookies)));
            let _ = p.send_event(UserEvent::Filters);
        });
    }

    /// Listes de sites dangereux : lues et mises à jour en arrière-plan.
    fn start_threats(&self) {
        let (on, p) = (self.store.lock().unwrap().settings.threats, self.proxy.clone());
        std::thread::spawn(move || {
            threats::refresh(on, &data_dir().join("filters"));
            let _ = p.send_event(UserEvent::Filters);
        });
    }

    fn save_session(&self) {
        self.session_dirty.set(true);
    }

    fn save_session_now(&mut self) {
        self.session_dirty.set(false);
        self.last_session_save = Instant::now();
        // Une fenêtre : ses onglets (sauf privés), l'onglet affiché et ses groupes.
        fn window(tabs: &[Tab], active: u32, groups: &[store::Group]) -> store::SessionWindow {
            let mut w = store::SessionWindow { groups: groups.to_vec(), ..Default::default() };
            for t in tabs.iter().filter(|t| !t.private) {
                if t.id == active {
                    w.active = w.tabs.len();
                }
                w.tabs.push(SessionTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned, group: t.group, container: t.container, custom_title: t.custom_title.clone(), seen: t.last_seen,
                    resume: t.resume.as_ref().filter(|r| r.0 == t.url).map(|r| (r.1, r.2)) });
            }
            w
        }
        let main = window(&self.tabs, self.active, &self.groups);
        let session = Session {
            tabs: main.tabs,
            active: main.active,
            groups: main.groups,
            windows: self
                .others
                .iter()
                .map(|w| window(&w.tabs, w.active, &w.groups))
                .filter(|w| !w.tabs.is_empty())
                .collect(),
        };
        self.store.lock().unwrap().save_session(&session);
    }

    fn reopen_tab(&mut self) {
        let Some((url, title, pos, container)) = self.closed.pop() else { return };
        let id = self.add_tab(url, title, false, None);
        self.set_container(id, container);
        if let Some(i) = self.index_of(id) {
            let t = self.tabs.remove(i);
            self.tabs.insert(pos.min(self.tabs.len()), t);
        }
        self.select(id);
        self.save_session();
    }

    /// Remet un onglet rouvert dans son conteneur, s'il existe toujours.
    fn set_container(&mut self, id: u32, container: Option<u32>) {
        let known = container.filter(|c| self.store.lock().unwrap().settings.containers.iter().any(|x| x.id == *c));
        if let Some(t) = self.tab_mut(id) {
            t.container = known;
        }
    }

    // ----- Suggestions de la barre d'adresse -----

    /// L'utilisateur a tapé quelque chose : liste locale tout de suite, suggestions du moteur ensuite.
    fn update_suggest(&mut self, typed: &str) {
        self.suggest_typed = typed.to_string();
        self.suggest_sel = None;
        self.suggest_gen += 1;
        let q = typed.trim().to_string();
        if q.is_empty() {
            self.close_suggest();
            return;
        }
        self.build_suggestions();
        self.show_suggest();

        let engine = self.engine();
        let allow_remote = self.store.lock().unwrap().settings.suggest;
        let private = self.current().map(|t| t.private).unwrap_or(false);
        if allow_remote && !private && is_search_text(&q, engine) && suggest::endpoint(engine.id, &self.lang).is_some() {
            let (gen, p, id, enc, lang) = (self.suggest_gen, self.proxy.clone(), engine.id, url_encode(&q), self.lang.clone());
            std::thread::spawn(move || {
                let list = suggest::fetch(id, &lang, &enc, 6);
                let _ = p.send_event(UserEvent::Remote(gen, list));
            });
        }
    }

    fn build_suggestions(&mut self) {
        let q = self.suggest_typed.trim().to_string();
        let engine = self.engine();
        let local = self.store.lock().unwrap().suggest(&q, 4);
        // Le texte tapé d'abord : ouvrir l'adresse ou lancer la recherche.
        let target = resolve_input(&q, engine);
        let mut list = vec![if target.starts_with(engine.search_url) {
            Suggestion {
                kind: "search", title: q.clone(), sub: i18n::tr(&self.lang, "Rechercher avec {0}", &[engine.name]),
                target, preview: q.clone(),
            }
        } else {
            Suggestion { kind: "url", title: q.clone(), sub: "Aller à cette adresse".into(), target, preview: q.clone() }
        }];
        for r in self.remote.iter().filter(|r| r.trim() != q).take(5) {
            list.push(Suggestion {
                kind: "search", title: r.clone(), sub: String::new(),
                target: format!("{}{}", engine.search_url, url_encode(r)), preview: r.clone(),
            });
        }
        for (url, title, kind) in local {
            let title = if title.is_empty() { url.clone() } else { title };
            list.push(Suggestion { kind, sub: display_url(&url), title, preview: url.clone(), target: url });
        }
        self.suggestions = list;
    }

    fn show_suggest(&mut self) {
        let key = self.key;
        let h = 10.0 + 36.0 * self.suggestions.len() as f64;
        let bounds = rect(self.bar.0, TABS_H + NAV_H - 5.0, self.bar.1, h);
        if self.suggest_view.is_none() {
            let p = self.proxy.clone();
            let html = include_str!("suggest.html").replace("{{I18N}}", &self.head());
            let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
                .with_bounds(bounds)
                .with_html(html)
                // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
                .with_drag_drop_handler(|_| true)
                .with_focused(false)
                .with_ipc_handler(move |req| {
                    if !from_chrome(&req) { return; }
                    let _ = p.send_event(UserEvent::WinCmd(key, req.body().to_string()));
                });
            self.suggest_view = self.host.build(builder).ok();
        } else if let Some(v) = &self.suggest_view {
            let _ = v.set_bounds(bounds);
        }
        let items: Vec<_> = self
            .suggestions
            .iter()
            .map(|s| json!({ "kind": s.kind, "title": s.title, "sub": s.sub }))
            .collect();
        let state = json!({ "items": items, "sel": self.suggest_sel, "typed": self.suggest_typed.trim() });
        if let Some(v) = &self.suggest_view {
            // La page vient peut-être d'être créée : on réessaie jusqu'à ce que render existe.
            let _ = v.evaluate_script(&format!(
                "(function f(n){{ if (window.render) render({state}); else if (n) setTimeout(() => f(n-1), 30); }})(40)"
            ));
        }
    }

    fn close_suggest(&mut self) {
        self.suggest_view = None;
        self.suggestions.clear();
        self.remote.clear();
        self.suggest_sel = None;
        self.suggest_gen += 1;
    }

    fn move_suggest(&mut self, delta: i32) {
        if self.suggestions.is_empty() {
            return;
        }
        let n = self.suggestions.len() as i32;
        let cur = self.suggest_sel.map(|i| i as i32).unwrap_or(-1);
        let next = cur + delta;
        let next = if next < -1 { n - 1 } else { next };
        self.suggest_sel = if next < 0 || next >= n { None } else { Some(next as usize) };
        let text = match self.suggest_sel {
            Some(i) => self.suggestions[i].preview.clone(),
            None => self.suggest_typed.clone(),
        };
        let _ = self.toolbar.evaluate_script(&format!("previewSuggest({})", js_str(&text)));
        self.show_suggest();
    }

    /// Charge une adresse dans un onglet ouvert. Entre une page protégée de Lynxi et un site, l'onglet change de vue :
    /// elles n'ont pas le même profil du moteur (voir pages::guarded).
    fn go(&mut self, id: u32, url: &str) {
        let own = own_view(url);
        let Some(t) = self.tab_mut(id) else { return };
        let Some(v) = &t.view else { return };
        if t.own == own {
            let _ = v.load_url(url);
            return;
        }
        // Une page de site peut encore travailler : la fermer d'un coup ferait planter le moteur (voir win::retire).
        // Un nouvel onglet prend donc la place du sien.
        if own && internal_page(&t.url).is_none() {
            let (from, private, pinned, group) = (t.url.clone(), t.private, t.pinned, t.group);
            let new = self.add_tab(url.to_string(), String::new(), private, Some(id));
            if let Some(n) = self.tab_mut(new) {
                (n.before, n.pinned, n.group) = (Some(from), pinned, group);
            }
            self.select(new);
            self.close_tab(id);
            return;
        }
        t.close_view();
        t.before = Some(std::mem::replace(&mut t.url, url.to_string()));
        t.title.clear();
        t.icon.clear();
        t.zoom = 1.0;
        if id == self.active || self.split.is_some_and(|(a, b)| a == id || b == id) {
            self.select(self.active);
        }
    }

    fn open_target(&mut self, target: &str) {
        self.close_suggest();
        let _ = self.toolbar.evaluate_script("doneEditing()");
        let target = self.vet(self.active, target.to_string());
        if let Some(t) = self.current() {
            adblock::expect_navigation(t.id);
            self.go(self.active, &target);
            if let Some(v) = self.current().and_then(|t| t.view.as_ref()) { let _ = v.focus(); }
        }
    }

    /// Ouvre une fenêtre surgissante. Un second clic sur le même bouton la referme.
    fn open_popup(&mut self, kind: &str, html: String, x: f64, y: f64, w: f64, h: f64) {
        let key = self.key;
        if self.popup.as_ref().map(|p| p.kind == kind).unwrap_or(false) {
            self.close_popup();
            return;
        }
        self.close_popup();
        if self.popup_closed.0 == kind && self.popup_closed.1.elapsed() < Duration::from_millis(300) {
            return;
        }
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        let x = x.min(size.width - w - 4.0).max(0.0);
        let p = self.proxy.clone();
        let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
            .with_bounds(rect(x, y, w, h))
            .with_html(html)
            // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
            .with_drag_drop_handler(|_| true)
            .with_focused(true)
            .with_ipc_handler(move |req| {
                if !from_chrome(&req) { return; }
                let _ = p.send_event(UserEvent::WinCmd(key, req.body().to_string()));
            });
        if let Ok(view) = self.host.build(builder) {
            let _ = view.focus();
            self.popup = Some(Popup { kind: kind.to_string(), view, x, y, w });
        }
    }

    fn close_popup(&mut self) {
        if let Some(p) = self.popup.take() {
            self.popup_closed = (p.kind, Instant::now());
            if let Some(t) = self.current() {
                if let Some(v) = &t.view { let _ = v.focus(); }
            }
        }
    }

    fn open_menu(&mut self) {
        let zoom = (self.current().map(|t| t.zoom).unwrap_or(1.0) * 100.0).round();
        let html = include_str!("menu.html")
            .replace("{{ZOOM}}", &zoom.to_string())
            .replace("{{I18N}}", &self.head());
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        let x = self.menu_x(size.width);
        self.open_popup("menu", html, x, TABS_H + NAV_H - 4.0, MENU_W, 440.0);
    }

    /// Position horizontale du menu ⋮ : à droite, ou à gauche en arabe (interface inversée).
    fn menu_x(&self, width: f64) -> f64 {
        if self.lang == "ar" { 6.0 } else { (width - MENU_W - 6.0 - self.border()).max(0.0) }
    }

    /// Menu contextuel générique (liste d'éléments décrite en JSON).
    fn open_ctx(&mut self, kind: &str, items: serde_json::Value, x: f64, y: f64) {
        // Le texte venu des sites est inséré en dernier, et jamais tel quel dans le <script>.
        let html = include_str!("ctxmenu.html")
            .replace("{{I18N}}", &self.head())
            .replace("{{ITEMS}}", &script_json(&items.to_string()));
        self.open_popup(kind, html, x, y, 280.0, 300.0);
    }

    /// Coordonnées envoyées par la barre d'outils ou la colonne d'onglets → coordonnées de la fenêtre.
    fn popup_pos(&self, args: &[&str]) -> (f64, f64) {
        let x: f64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let y: f64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(TABS_H);
        let side = args.get(3) == Some(&"side");
        let b = self.border();
        if side { (b + x, self.toolbar_height() + y) } else { (b + x, y) }
    }

    /// Menu d'un onglet (clic droit).
    fn tab_menu(&mut self, args: &[&str]) {
        let Some(id) = args.first().and_then(|v| v.parse::<u32>().ok()) else { return };
        let Some(t) = self.tab(id) else { return };
        let (pinned, muted, group) = (t.pinned, t.muted, t.group);
        let tr = |s: &str| i18n::tr(&self.lang, s, &[]);
        let mut items = vec![
            json!({ "label": tr("Nouvel onglet à droite"), "cmd": format!("newright:{id}") }),
            json!({ "label": tr("Actualiser"), "cmd": format!("reloadtab:{id}") }),
            json!({ "label": tr("Dupliquer"), "cmd": format!("dup:{id}") }),
            json!({ "label": tr(if pinned { "Détacher" } else { "Épingler" }), "cmd": format!("pin:{id}") }),
            json!({ "label": tr(if muted { "Réactiver le son" } else { "Couper le son" }), "cmd": format!("mute:{id}") }),
            json!({ "label": tr("Renommer l'onglet…"), "cmd": format!("renametab:{}", args.join(",")) }),
        ];
        let sync_on = { let st = self.store.lock().unwrap(); !st.settings.sync_dir.is_empty() && st.settings.sync_more };
        if sync_on && !t.private && t.url.starts_with("http") {
            items.push(json!({ "label": tr("Envoyer à mon autre PC"), "cmd": format!("sendtab:{id}") }));
        }
        items.push(json!({ "sep": true }));
        if !pinned {
            items.push(json!({ "label": tr("Ajouter à un nouveau groupe"), "cmd": format!("newgroup:{id}") }));
            for g in self.groups.iter().filter(|g| Some(g.id) != group) {
                let name = if g.name.is_empty() { tr("Groupe sans nom") } else { g.name.clone() };
                let color = GROUP_COLORS.iter().find(|c| c.0 == g.color).map(|c| c.1).unwrap_or("#8e8c86");
                items.push(json!({ "label": i18n::tr(&self.lang, "Ajouter au groupe « {0} »", &[&name]), "cmd": format!("togroup:{id},{}", g.id), "dot": color }));
            }
            if group.is_some() {
                items.push(json!({ "label": tr("Retirer du groupe"), "cmd": format!("ungroup:{id}") }));
            }
            items.push(json!({ "sep": true }));
        }
        if self.split.map(|(a, b)| a == id || b == id).unwrap_or(false) {
            items.push(json!({ "label": tr("Fermer l'écran partagé"), "cmd": "unsplit" }));
        } else if id != self.active {
            items.push(json!({ "label": tr("Écran partagé avec l'onglet actif"), "cmd": format!("split:{id}") }));
        }
        if self.tabs.len() > 1 {
            items.push(json!({ "label": tr("Déplacer vers une nouvelle fenêtre"), "cmd": format!("movewindow:{id}") }));
        }
        // Remettre l'onglet dans une autre fenêtre (par exemple celle d'où il a été sorti).
        for w in self.others.iter().take(6) {
            let Some(t) = w.tabs.iter().find(|t| t.id == w.active) else { continue };
            let title = [&t.custom_title, &t.title].into_iter().find(|s| !s.trim().is_empty()).cloned().unwrap_or_else(|| "Lynxi".into());
            let short: String = if title.chars().count() > 40 { title.chars().take(39).chain(std::iter::once('…')).collect() } else { title };
            items.push(json!({ "label": i18n::tr(&self.lang, "Déplacer vers la fenêtre « {0} »", &[&short]), "cmd": format!("towindow:{id},{}", w.key) }));
        }
        if !self.tab(id).map(|t| t.private).unwrap_or(true) {
            let (x, y) = (args.get(1).copied().unwrap_or("0"), args.get(2).copied().unwrap_or("0"));
            items.push(json!({ "label": tr("Rouvrir dans un conteneur"), "cmd": format!("reopenin:{id},{x},{y}") }));
        }
        items.push(json!({ "sep": true }));
        items.push(json!({ "label": tr("Fermer"), "cmd": format!("close:{id}"), "sc": "Ctrl+W" }));
        items.push(json!({ "label": tr("Fermer les autres onglets"), "cmd": format!("closeothers:{id}") }));
        items.push(json!({ "label": tr("Fermer les onglets à droite"), "cmd": format!("closeright:{id}") }));
        let (x, y) = self.popup_pos(args);
        self.open_ctx("tabctx", json!(items), x, y);
    }

    /// Menu d'un groupe : nom, couleur, dégrouper, fermer.
    fn group_menu(&mut self, args: &[&str]) {
        let Some(gid) = args.first().and_then(|v| v.parse::<u32>().ok()) else { return };
        let Some(g) = self.groups.iter().find(|g| g.id == gid).cloned() else { return };
        let tr = |s: &str| i18n::tr(&self.lang, s, &[]);
        let colors: Vec<_> = GROUP_COLORS.iter().map(|(id, c)| json!([id, c])).collect();
        let items = json!([
            { "input": { "value": g.name, "cmd": format!("grouprename:{gid}"), "placeholder": tr("Nom du groupe") } },
            { "colors": { "value": g.color, "cmd": format!("groupcolor:{gid}"), "list": colors } },
            { "sep": true },
            { "label": tr("Nouvel onglet dans le groupe"), "cmd": format!("groupnewtab:{gid}") },
            { "label": tr("Dégrouper"), "cmd": format!("groupungroup:{gid}") },
            { "label": tr("Fermer le groupe"), "cmd": format!("groupclose:{gid}") },
        ]);
        let (x, y) = self.popup_pos(args);
        self.open_ctx("groupctx", items, x, y);
    }

    /// Recherche parmi les onglets ouverts (bouton ⌄, Ctrl+Maj+A).
    /// Entrées des onglets ouverts et rangés, pour la recherche d'onglets et la palette de commandes.
    fn tab_entries(&self) -> Vec<serde_json::Value> {
        let open = self.tr("Onglets ouverts", &[]);
        let mut items: Vec<_> = self
            .tabs
            .iter()
            .map(|t| json!({
                "s": open, "t": self.tab_label(t), "u": display_url(&t.url),
                "icon": if t.private { String::new() } else { t.icon.clone() },
                "on": t.id == self.active, "audible": t.audible, "cmd": format!("select:{}", t.id), "x": format!("close:{}", t.id),
            }))
            .collect();
        let archived = self.tr("Onglets rangés", &[]);
        let st = self.store.lock().unwrap();
        for (pc, tabs) in &st.remote_tabs {
            let section = self.tr("Ouverts sur {0}", &[pc]);
            items.extend(tabs.iter().map(|(url, title)| json!({
                "s": section, "t": if title.is_empty() { url.clone() } else { title.clone() }, "u": display_url(url),
                "cmd": format!("opentab:{url}"), "few": true,
            })));
        }
        items.extend(st.archived.iter().map(|a| json!({
            "s": archived, "t": if a.title.is_empty() { a.url.clone() } else { a.title.clone() }, "u": display_url(&a.url),
            "icon": a.icon, "cmd": format!("unarchive:{}", a.url), "x": format!("archivedel:{}", a.url), "few": true,
        })));
        items
    }

    /// Titre affiché d'un onglet : le nom choisi, sinon celui de la page.
    fn tab_label(&self, t: &Tab) -> String {
        if !t.custom_title.is_empty() {
            t.custom_title.clone()
        } else if t.title.is_empty() {
            display_url(&t.url)
        } else {
            t.title.clone()
        }
    }

    fn search_popup(&mut self, kind: &str, placeholder: &str, items: Vec<serde_json::Value>) {
        // Titres des pages : écrits par les sites, donc échappés pour le <script>.
        let html = include_str!("tabsearch.html")
            .replace("{{I18N}}", &self.head())
            .replace("{{PLACEHOLDER}}", &self.tr(placeholder, &[]))
            .replace("{{ITEMS}}", &script_json(&json!(items).to_string()));
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        if kind == "palette" {
            let w = 520.0_f64.min(size.width - 20.0);
            self.open_popup(kind, html, (size.width - w) / 2.0, TABS_H + 8.0, w, 480.0);
            return;
        }
        let x = if self.lang == "ar" { size.width - 380.0 } else { self.border() + 6.0 };
        self.open_popup(kind, html, x, TABS_H, 370.0, 460.0);
    }

    fn tab_search(&mut self) {
        let items = self.tab_entries();
        self.search_popup("tabsearch", "Rechercher dans les onglets", items);
    }

    /// Palette de commandes (F2) : toutes les actions, les onglets ouverts et rangés.
    fn palette(&mut self) {
        let custom: std::collections::HashMap<String, String> = {
            let st = self.store.lock().unwrap();
            st.settings.shortcuts.iter().map(|(c, a)| (a.clone(), c.clone())).collect()
        };
        let pretty = |c: &str| {
            c.split('+')
                .map(|p| match p { "ctrl" => "Ctrl".to_string(), "alt" => "Alt".into(), "shift" => self.tr("Maj", &[]), p => p.to_uppercase() })
                .collect::<Vec<_>>()
                .join("+")
        };
        let section = self.tr("Commandes", &[]);
        let mut items: Vec<serde_json::Value> = SHORTCUTS
            .iter()
            .filter(|(a, ..)| *a != "palette")
            .map(|(a, label, def)| {
                let sc = custom.get(*a).map(|c| pretty(c)).unwrap_or_else(|| self.tr(def, &[]));
                json!({ "s": section, "t": self.tr(label, &[]), "k": label, "sc": sc, "cmd": a, "glyph": "›" })
            })
            .collect();
        for (cmd, label) in [
            ("settings", "Paramètres"), ("privacy", "Rapport de confidentialité"), ("passwords", "Mots de passe"),
            ("extensions", "Extensions"), ("profiles", "Profils"), ("countrytab", "Onglet dans un autre pays"),
            ("containertab", "Onglet dans un conteneur"), ("verticaltabs", "Onglets verticaux"), ("panelbar", "Panneau latéral"),
            ("readersite", "Toujours ouvrir ce site en mode lecture"), ("screenshotfull", "Capturer la page entière"),
        ] {
            items.push(json!({ "s": section, "t": self.tr(label, &[]), "k": label, "cmd": cmd, "glyph": "›" }));
        }
        items.extend(self.tab_entries());
        self.search_popup("palette", "Tape une commande ou le nom d'un onglet", items);
    }

    /// Menu « Outils de la page » (menu ⋮) : ce qu'on fait avec la page affichée.
    fn page_tools_menu(&mut self) {
        let Some(t) = self.current() else { return };
        let (id, url) = (t.id, t.url.clone());
        let web = url.starts_with("http") && internal_page(&url).is_none();
        let host = adblock::host_of(&url);
        let (reader_site, sync_on) = {
            let st = self.store.lock().unwrap();
            (st.settings.reader_sites.contains(&host), !st.settings.sync_dir.is_empty() && st.settings.sync_more)
        };
        let tr = |s: &str| i18n::tr(&self.lang, s, &[]);
        let mut items = vec![json!({ "label": tr("Enregistrer la page"), "cmd": "savepage", "sc": "Ctrl+S" })];
        if web {
            let clean = cleanurl::clean(&url).unwrap_or_else(|| url.clone());
            items.push(json!({ "label": tr("Code QR de la page"), "cmd": "qrcode" }));
            items.push(json!({ "label": tr("Copier le lien propre"), "cmd": "copied", "copy": clean }));
            items.push(json!({ "label": tr("Masquer un élément de la page"), "cmd": "hideelement" }));
            items.push(json!({ "sep": true }));
            items.push(json!({ "label": tr("Lire à voix haute"), "cmd": "readaloud" }));
            let mark = if reader_site { " ✓" } else { "" };
            items.push(json!({ "label": format!("{}{mark}", tr("Toujours ouvrir ce site en mode lecture")), "cmd": "readersite" }));
            if sync_on && !self.tab(id).map(|t| t.private).unwrap_or(true) {
                items.push(json!({ "label": tr("Envoyer à mon autre PC"), "cmd": format!("sendtab:{id}") }));
            }
        }
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        let x = self.menu_x(size.width);
        self.open_ctx("pagetools", json!(items), x, TABS_H + NAV_H - 4.0);
    }

    /// Code QR de l'adresse de la page (lien propre), pour l'ouvrir sur un téléphone.
    fn qr_popup(&mut self) {
        let Some(url) = self.current().map(|t| t.url.clone()) else { return };
        if !url.starts_with("http") || internal_page(&url).is_some() {
            return;
        }
        let url = cleanurl::clean(&url).unwrap_or(url);
        let Ok(code) = qrcode::QrCode::new(url.as_bytes()) else { return };
        let svg = code.render::<qrcode::render::svg::Color>().min_dimensions(232, 232).dark_color(qrcode::render::svg::Color("#000")).light_color(qrcode::render::svg::Color("#fff")).build();
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let html = format!(
            r#"<!DOCTYPE html><html><head><meta charset="utf-8"><script>{head}</script><style>
* {{ box-sizing: border-box; margin: 0; }} html, body {{ overflow: hidden; background: var(--c1); }}
body {{ color: var(--fg); font: 13px system-ui, "Segoe UI", sans-serif; border: 1px solid var(--c5); padding: 14px; text-align: center; user-select: none; }}
.qr {{ background: #fff; border-radius: 10px; padding: 8px; display: inline-block; line-height: 0; }} .qr svg {{ width: 232px; height: 232px; }}
.u {{ margin-top: 10px; color: var(--muted); font-size: 11.5px; word-break: break-all; max-height: 3.2em; overflow: hidden; user-select: text; }}
.h {{ margin-top: 8px; }}
</style></head><body><div class="qr">{svg}</div><p class="h">{hint}</p><p class="u">{url}</p>
<script>const send = (m) => window.ipc.postMessage(m); let c = false; const close = () => {{ if (!c) {{ c = true; send("popupclose"); }} }};
addEventListener("keydown", (e) => {{ if (e.key === "Escape") close(); }}); addEventListener("blur", close);
addEventListener("load", () => {{ send("popupsize:" + Math.ceil(document.body.getBoundingClientRect().height)); window.focus(); }});</script></body></html>"#,
            head = self.head(),
            hint = esc(&self.tr("Scanne ce code avec ton téléphone pour ouvrir la page.", &[])),
            url = esc(&url),
        );
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        let x = self.menu_x(size.width) + MENU_W - 280.0;
        self.open_popup("qr", html, x, TABS_H + NAV_H - 4.0, 280.0, 340.0);
    }

    /// Contrôle du son : ce qui joue dans les onglets de la fenêtre, avec lecture/pause et morceau suivant.
    fn media_menu(&mut self, arg: &str) {
        let args: Vec<&str> = std::iter::once("0").chain(arg.split(',')).collect();
        let tr = |s: &str| i18n::tr(&self.lang, s, &[]);
        let mut items = Vec::new();
        for t in &self.tabs {
            let Some(m) = &t.media else {
                if t.audible {
                    items.push(json!({ "label": format!("🔊 {}", self.tab_label(t)), "cmd": format!("select:{}", t.id), "img": if t.private { "" } else { &t.icon } }));
                    items.push(json!({ "label": tr(if t.muted { "Réactiver le son" } else { "Couper le son" }), "cmd": format!("mute:{}", t.id) }));
                    items.push(json!({ "sep": true }));
                }
                continue;
            };
            if !(t.audible || m["p"].as_bool() == Some(true)) {
                continue;
            }
            let title = m["t"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| self.tab_label(t));
            let artist = m["a"].as_str().unwrap_or("");
            let label = if artist.is_empty() { title } else { format!("{title} — {artist}") };
            // Onglet privé ou « autre pays » : pas d'image, ce menu la chargerait hors de l'onglet (sans Tor).
            let img = if t.private { String::new() } else { m["img"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| t.icon.clone()) };
            items.push(json!({ "label": label, "cmd": format!("select:{}", t.id), "img": img }));
            let playing = m["p"].as_bool() == Some(true);
            items.push(json!({ "label": format!("{}  {}", if playing { "⏸" } else { "▶" }, tr(if playing { "Pause" } else { "Lecture" })), "cmd": format!("mediacmd:{},toggle", t.id) }));
            if m["n"].as_bool() == Some(true) {
                items.push(json!({ "label": format!("⏭  {}", tr("Morceau suivant")), "cmd": format!("mediacmd:{},next", t.id) }));
            }
            if m["b"].as_bool() == Some(true) {
                items.push(json!({ "label": format!("⏮  {}", tr("Morceau précédent")), "cmd": format!("mediacmd:{},prev", t.id) }));
            }
            items.push(json!({ "label": format!("{}  {}", if t.muted { "🔈" } else { "🔇" }, tr(if t.muted { "Réactiver le son" } else { "Couper le son" })), "cmd": format!("mute:{}", t.id) }));
            items.push(json!({ "sep": true }));
        }
        if items.is_empty() {
            items.push(json!({ "label": tr("Rien ne joue en ce moment"), "cmd": "popupclose" }));
        }
        let (x, y) = self.popup_pos(&args);
        self.open_ctx("media", json!(items), x - 260.0, y);
    }

    /// État de Tor pour la page « autre pays ».
    fn tor_status(&self, err: &str) -> serde_json::Value {
        let country = self.tor.as_ref().map(|t| t.country.clone()).unwrap_or_default();
        json!({
            "available": tor::available(),
            "running": self.tor.is_some(),
            "progress": self.tor.as_ref().map(|t| t.progress).unwrap_or(0),
            "country": country,
            "error": err,
            "countries": tor::COUNTRIES.iter().map(|c| json!([c.0, i18n::tr(&self.lang, c.1, &[]), tor::flag(c.0)])).collect::<Vec<_>>(),
        })
    }

    fn refresh_country_pages(&self) {
        for t in self.all_tabs().filter(|t| t.country.is_some()) {
            if let (Some(v), Some("country")) = (&t.view, internal_page(&t.url)) {
                let _ = v.evaluate_script("window.refresh && refresh()");
            }
        }
    }

    /// Choix du pays (menu ⋮ ou bouton du pays dans la barre d'adresse).
    fn country_menu(&mut self, cmd: &str, arg: &str) {
        let args: Vec<&str> = std::iter::once("0").chain(arg.split(',')).collect();
        let current = self.current().and_then(|t| t.country.clone());
        let items: Vec<_> = tor::COUNTRIES.iter().map(|c| {
            let name = i18n::tr(&self.lang, c.1, &[]);
            let mark = if current.as_deref() == Some(c.0) { " ✓" } else { "" };
            json!({ "label": format!("{name}{mark}"), "cmd": format!("{cmd}:{}", c.0), "img": tor::flag(c.0) })
        }).collect();
        let (x, y) = if arg.is_empty() {
            let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
            (self.menu_x(size.width), TABS_H + NAV_H - 4.0)
        } else {
            self.popup_pos(&args)
        };
        self.open_ctx("country", json!(items), x, y);
    }

    /// Liste des conteneurs (pour ouvrir un onglet, ou rouvrir l'onglet `tab` dans l'un d'eux).
    fn container_menu(&mut self, cmd: &str, tab: Option<u32>, arg: &str) {
        let args: Vec<&str> = std::iter::once("0").chain(arg.split(',')).collect();
        let current = tab.and_then(|t| self.tab(t)).and_then(|t| t.container);
        let prefix = match tab { Some(t) => format!("{cmd}:{t},"), None => format!("{cmd}:") };
        let mut items: Vec<_> = self.store.lock().unwrap().settings.containers.iter().map(|c| {
            let mark = if current == Some(c.id) { " ✓" } else { "" };
            json!({ "label": format!("{}{mark}", i18n::tr(&self.lang, &c.name, &[])), "cmd": format!("{prefix}{}", c.id), "dot": c.color })
        }).collect();
        if tab.is_some() && current.is_some() {
            items.push(json!({ "label": self.tr("Sans conteneur", &[]), "cmd": format!("{prefix}0") }));
        }
        items.push(json!({ "sep": true }));
        items.push(json!({ "label": self.tr("Gérer les conteneurs", &[]), "cmd": "settings" }));
        let (x, y) = if arg.is_empty() {
            let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
            (self.menu_x(size.width), TABS_H + NAV_H - 4.0)
        } else {
            self.popup_pos(&args)
        };
        self.open_ctx("container", json!(items), x, y);
    }

    /// Ouvre un onglet qui passe par Tor, avec une sortie dans le pays choisi.
    fn open_country_tab(&mut self, cc: &str) {
        if tor::country(cc).is_none() {
            return;
        }
        if !tor::available() {
            let text = self.tr("Tor est introuvable. Réinstalle Lynxi pour utiliser les onglets dans un autre pays.", &[]);
            self.show_info(text, vec![], Some(8));
            return;
        }
        self.ensure_tor(cc);
        let id = self.add_tab(internal_url("country"), String::new(), true, Some(self.active));
        if let Some(t) = self.tab_mut(id) {
            t.country = Some(cc.to_string());
        }
        self.select(id);
    }

    /// Lance Tor (ou change son pays de sortie).
    fn ensure_tor(&mut self, cc: &str) {
        match &mut self.tor {
            Some(t) if t.country == cc => {}
            Some(t) => {
                t.set_country(cc);
                // Les onglets déjà ouverts passent aussi par le nouveau pays.
                let tabs = self.tabs.iter_mut().chain(self.others.iter_mut().flat_map(|w| w.tabs.iter_mut()));
                for tab in tabs.filter(|t| t.country.is_some()) {
                    tab.country = Some(cc.to_string());
                    if let Some(v) = &tab.view {
                        #[cfg(windows)]
                        if let Some(c) = tor::country(cc) { win::set_timezone(v, c.2); }
                        let _ = v.reload();
                    }
                }
            }
            None => {
                // Tor s'était arrêté : ses onglets utilisent encore l'ancien port, ils sont recréés avec le nouveau.
                let mut old = false;
                let tabs = self.tabs.iter_mut().chain(self.others.iter_mut().flat_map(|w| w.tabs.iter_mut()));
                for tab in tabs.filter(|t| t.country.is_some()) {
                    tab.country = Some(cc.to_string());
                    old |= tab.view.is_some();
                    tab.close_view();
                }
                self.tor_context = None;
                self.tor_protocol = false;
                match tor::Tor::start(cc, data_dir().join("tor"), self.proxy.clone()) {
                    Ok(t) => self.tor = Some(t),
                    Err(e) => {
                        let text = self.tr("Impossible de lancer Tor : {0}", &[&e]);
                        self.show_info(text, vec![], Some(8));
                    }
                }
                if old && self.tor.is_some() {
                    self.for_all_windows(|w| {
                        if w.current().is_some_and(|t| t.country.is_some() && t.view.is_none()) {
                            w.select(w.active);
                        }
                    });
                }
            }
        }
        let status = self.tor_status("");
        self.store.lock().unwrap().tor_status = status;
        self.refresh_country_pages();
        self.sync();
    }

    /// Crée la barre du panneau latéral si elle est activée.
    fn ensure_strip(&mut self) {
        let key = self.key;
        let on = self.store.lock().unwrap().settings.panel_bar;
        if !on {
            self.strip = None;
            self.panel_open = None;
            return;
        }
        if self.strip.is_some() {
            return;
        }
        let p = self.proxy.clone();
        let html = include_str!("sidepanel.html").replace("{{I18N}}", &self.head());
        let (r, g, b) = theme::background(&self.store.lock().unwrap().settings);
        let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
            .with_bounds(rect(0.0, TABS_H + NAV_H, STRIP_W, 400.0))
            .with_html(html)
            // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
            .with_drag_drop_handler(|_| true)
            .with_background_color((r, g, b, 255))
            .with_ipc_handler(move |req| {
                if !from_chrome(&req) { return; }
                let _ = p.send_event(UserEvent::WinCmd(key, req.body().to_string()));
            });
        self.strip = self.host.build(builder).ok();
    }

    /// Envoie la liste des sites à la barre du panneau.
    fn sync_panels(&self) {
        if let Some(s) = &self.strip {
            let items = self.store.lock().unwrap().settings.panels.clone();
            let state = json!({ "items": items, "open": self.panel_open });
            let _ = s.evaluate_script(&format!("render({state})"));
        }
    }

    /// Ouvre (ou referme) un site dans le panneau. 0 = liste de lecture.
    fn toggle_panel(&mut self, pid: u32) {
        if self.panel_open == Some(pid) {
            self.panel_open = None;
        } else {
            let url = if pid == 0 {
                Some(internal_url("reading"))
            } else if pid == NOTES_PANEL {
                Some(internal_url("notes"))
            } else {
                self.store.lock().unwrap().settings.panels.iter().find(|p| p.id == pid).map(|p| p.url.clone())
            };
            let Some(url) = url else { return };
            if !self.panel_views.contains_key(&pid) {
                if let Some(v) = self.create_view(PANEL_BASE + pid, url, false) {
                    self.panel_views.insert(pid, v);
                }
            } else if pid == 0 {
                if let Some(v) = self.panel_views.get(&0) { let _ = v.reload(); }
            }
            self.panel_open = Some(pid);
        }
        self.layout();
        if let Some(v) = self.panel_open.and_then(|p| self.panel_views.get(&p)) {
            let _ = v.focus();
        }
        self.sync_panels();
    }

    /// Menu d'un site du panneau (clic droit).
    fn panel_menu(&mut self, arg: &str) {
        let args: Vec<&str> = arg.split(',').collect();
        let Some(pid) = args.first().and_then(|v| v.parse::<u32>().ok()) else { return };
        let tr = |s: &str| i18n::tr(&self.lang, s, &[]);
        let items = json!([
            { "label": tr("Actualiser"), "cmd": format!("panelreload:{pid}") },
            { "label": tr("Ouvrir dans un onglet"), "cmd": format!("panelnewtab:{pid}") },
            { "sep": true },
            { "label": tr("Retirer du panneau"), "cmd": format!("panelremove:{pid}") },
        ]);
        let w = &self.host.window;
        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
        let x: f64 = args.get(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let y: f64 = args.get(2).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let strip_x = size.width - self.border() - STRIP_W;
        self.open_ctx("panelctx", items, strip_x + x - 280.0, self.toolbar_height() + y);
    }

    /// Commandes du panneau latéral.
    fn panel_command(&mut self, name: &str, arg: &str) -> bool {
        let pid: u32 = arg.split(',').next().and_then(|v| v.parse().ok()).unwrap_or(0);
        match name {
            "panelready" => self.sync_panels(),
            "panel" => self.toggle_panel(pid),
            "panelctx" => self.panel_menu(arg),
            "paneladd" => {
                // Ajoute le site de l'onglet actuel.
                let Some((url, title)) = self.current().filter(|t| t.url.starts_with("http") && internal_page(&t.url).is_none() && !t.private)
                    .map(|t| (t.url.clone(), t.title.clone())) else {
                    let text = self.tr("Ouvre d'abord le site à ajouter dans l'onglet actuel.", &[]);
                    self.show_info(text, vec![], Some(5));
                    return true;
                };
                let pid = {
                    let mut st = self.store.lock().unwrap();
                    let pid = st.settings.panels.iter().map(|p| p.id).max().unwrap_or(0) + 1;
                    let title = if title.is_empty() { adblock::host_of(&url) } else { title.chars().take(40).collect() };
                    st.settings.panels.push(store::PanelSite { id: pid, url, title, icon: String::new() });
                    st.save_settings();
                    pid
                };
                self.toggle_panel(pid);
            }
            "panelreload" => {
                if let Some(v) = self.panel_views.get(&pid) { let _ = v.reload(); }
            }
            "panelnewtab" => {
                let url = self.panel_views.get(&pid).and_then(|v| v.url().ok());
                if let Some(u) = url { self.open_tab(Some(u), false, Some(self.active)); }
            }
            "panelremove" => {
                {
                    let mut st = self.store.lock().unwrap();
                    st.settings.panels.retain(|p| p.id != pid);
                    st.save_settings();
                }
                if let Some(v) = self.panel_views.remove(&pid) { retire(v, PANEL_BASE + pid); }
                if self.panel_open == Some(pid) {
                    self.panel_open = None;
                }
                self.layout();
                self.sync_panels();
            }
            "panelbar" => {
                {
                    let mut st = self.store.lock().unwrap();
                    st.settings.panel_bar = !st.settings.panel_bar;
                    st.save_settings();
                }
                self.ensure_strip();
                self.layout();
            }
            _ => return false,
        }
        true
    }

    /// Miniature de l'onglet (pour l'aperçu au survol). Pas pour les onglets privés.
    fn capture_thumb(&self, id: u32) {
        #[cfg(windows)]
        if let Some(t) = self.tab(id).filter(|t| !t.private) {
            if let Some(v) = &t.view {
                let (_, _, w, h) = self.content_box();
                win::thumbnail(v, id, w, h, self.proxy.clone());
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(v) = self.tab(id).filter(|t| !t.private).and_then(|t| t.view.as_ref()) {
            linux::thumbnail(v, id, self.proxy.clone());
        }
        #[cfg(target_os = "macos")]
        if let Some(v) = self.tab(id).filter(|t| !t.private).and_then(|t| t.view.as_ref()) {
            mac::thumbnail(v, id, self.proxy.clone());
        }
    }

    /// Aperçu d'un onglet survolé : titre, adresse, miniature et mémoire.
    fn show_hover(&mut self, arg: &str) {
        let key = self.key;
        // La souris est sur les onglets : on prend une miniature fraîche de l'onglet affiché
        // (une page cachée ne se dessine plus, sa capture au moment où on la quitte peut être vide).
        if self.hover_tab.is_none() {
            self.capture_thumb(self.active);
        }
        let args: Vec<&str> = arg.split(',').collect();
        let Some(id) = args.first().and_then(|v| v.parse::<u32>().ok()) else { return };
        if self.popup.is_some() {
            return;
        }
        let Some(t) = self.tab(id) else { return };
        let title = if t.title.is_empty() { display_url(&t.url) } else { t.title.clone() };
        let url = if internal_page(&t.url).is_some() { display_url(&t.url) } else { adblock::host_of(&t.url) };
        let state = if t.view.is_none() {
            self.tr("Onglet déchargé : il se recharge quand tu cliques dessus.", &[])
        } else if t.suspended {
            self.tr("En veille", &[])
        } else {
            String::new()
        };
        let thumb = if t.id == self.active || t.private { String::new() } else { t.thumb.clone() };
        let data = json!({ "title": title, "url": url, "thumb": thumb, "state": state });
        let (x, y) = self.popup_pos(&args);
        let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
        let x = x.min(size.width - 290.0).max(4.0);
        if self.hover.is_none() {
            let p = self.proxy.clone();
            let html = include_str!("hovercard.html").replace("{{I18N}}", &self.head());
            let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
                .with_bounds(rect(x, y, 280.0, 80.0))
                .with_html(html)
                // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
                .with_drag_drop_handler(|_| true)
                .with_transparent(true)
                .with_focused(false)
                .with_ipc_handler(move |req| {
                    if !from_chrome(&req) { return; }
                    let _ = p.send_event(UserEvent::WinCmd(key, req.body().to_string()));
                });
            self.hover = self.host.build(builder).ok();
            if let Some(h) = &self.hover { let _ = h.set_visible(false); }
            // La page n'est pas encore prête : on réessaie juste après son chargement.
            let p = self.proxy.clone();
            let again = format!("hoverretry:{arg}");
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(250));
                let _ = p.send_event(UserEvent::WinCmd(key, again));
            });
            self.hover_tab = Some(id);
            return;
        }
        if let Some(h) = &self.hover {
            self.hover_pos = (x, y);
            let _ = h.evaluate_script(&format!("show({data})"));
            let _ = h.set_visible(true);
        }
        self.hover_tab = Some(id);
        #[cfg(windows)]
        if t_view_exists(self, id) {
            win::process_infos(&self.toolbar, self.proxy.clone());
        }
    }

    fn hide_hover(&mut self) {
        if self.hover_tab.take().is_some() {
            if let Some(h) = &self.hover {
                let _ = h.set_visible(false);
            }
        }
    }

    /// Lance une synchronisation en arrière-plan.
    fn start_sync(&mut self, first: bool) {
        if self.syncing {
            return;
        }
        let dir = self.store.lock().unwrap().settings.sync_dir.clone();
        let Some(pass) = sync::load_pass(&data_dir().join("profil")) else { return };
        if dir.is_empty() {
            return;
        }
        self.syncing = true;
        // Onglets ouverts dans toutes les fenêtres : visibles sur les autres PC (synchronisation étendue).
        let tabs: Vec<(String, String)> = self.tabs.iter().chain(self.others.iter().flat_map(|w| w.tabs.iter()))
            .filter(|t| Self::main_profile(t) && t.url.starts_with("http"))
            .map(|t| (t.url.clone(), t.title.clone()))
            .take(100)
            .collect();
        let mut st = self.store.lock().unwrap();
        st.open_tabs = tabs;
        st.sync_status = "running".into();
        drop(st);
        let (store, vault, p) = (self.store.clone(), self.vault.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let res = sync::run(&store, &vault, &dir, &pass);
            let _ = p.send_event(UserEvent::Synced(first, res));
        });
    }

    /// Recharge les pages internes ouvertes d'un type donné.
    fn refresh_pages(&self, page: &str) {
        for t in self.all_tabs() {
            if let (Some(v), Some(p)) = (&t.view, internal_page(&t.url)) {
                if p == page { let _ = v.evaluate_script("window.refresh && refresh()"); }
            }
        }
    }

    /// Menu du bouton Extensions de la barre d'outils.
    fn ext_menu(&mut self, arg: &str) {
        let args: Vec<&str> = std::iter::once("0").chain(arg.split(',')).collect();
        let loaded = self.store.lock().unwrap().ext_loaded.clone();
        let mut items = Vec::new();
        for e in extensions::installed(&extensions_dir(), &self.lang) {
            if loaded.iter().any(|(id, _, on)| *id == e.id && !on) {
                continue;
            }
            items.push(json!({ "label": e.name, "cmd": format!("extpopup:{}", e.id), "img": e.icon }));
        }
        if !items.is_empty() {
            items.push(json!({ "sep": true }));
        }
        items.push(json!({ "label": self.tr("Gérer les extensions", &[]), "cmd": "extensions" }));
        let (x, y) = self.popup_pos(&args);
        self.open_ctx("extmenu", json!(items), x - 250.0, y);
    }

    /// Ouvre la fenêtre d'une extension (sa page « popup ») sous la barre d'outils.
    fn ext_popup(&mut self, id: &str) {
        let Some(e) = extensions::installed(&extensions_dir(), &self.lang).into_iter().find(|e| e.id == id) else { return };
        match (&e.popup, &e.options) {
            (Some(p), _) => {
                let url = format!("chrome-extension://{}/{}", e.id, p);
                let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
                let x = if self.lang == "ar" { 8.0 } else { size.width - 420.0 };
                self.open_popup_url("extpopup", url, x, TABS_H + NAV_H - 4.0, 400.0, 560.0);
            }
            (None, Some(o)) => {
                let url = format!("chrome-extension://{}/{}", e.id, o);
                self.open_tab(Some(url), false, Some(self.active));
            }
            _ => self.open_internal("extensions"),
        }
    }

    /// Fenêtre surgissante qui affiche une adresse (page d'une extension).
    fn open_popup_url(&mut self, kind: &str, url: String, x: f64, y: f64, w: f64, h: f64) {
        self.close_popup();
        let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
            .with_bounds(rect(x.max(0.0), y, w, h))
            .with_url(url)
            .with_navigation_handler({
                // Un site ne s'ouvre pas ici, où il n'aurait ni bloqueur ni protection contre les virus.
                let px = self.proxy.clone();
                move |u: String| {
                    let site = openable(&u);
                    if site {
                        let _ = px.send_event(UserEvent::ExtLink(u));
                    }
                    !site
                }
            })
            .with_new_window_req_handler({
                let px = self.proxy.clone();
                move |u, _| {
                    // Une page de l'extension elle-même, ou un site : dans un onglet.
                    if openable(&u) || u.starts_with("chrome-extension://") {
                        let _ = px.send_event(UserEvent::ExtLink(u));
                    }
                    wry::NewWindowResponse::Deny
                }
            })
            .with_focused(true);
        if let Ok(view) = self.host.build(builder) {
            let _ = view.focus();
            self.popup = Some(Popup { kind: kind.to_string(), view, x, y, w });
        }
    }

    /// Tableau du gestionnaire des tâches : un rang par onglet, puis les processus de Lynxi.
    fn tasks_json(&self, procs: Vec<(u32, String, Vec<String>, u64)>) -> serde_json::Value {
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        let mut rows = Vec::new();
        let mut used = std::collections::HashSet::new();
        for t in &self.tabs {
            let title = if t.title.is_empty() { display_url(&t.url) } else { t.title.clone() };
            let page = t.view.as_ref().and_then(|v| v.url().ok()).unwrap_or_else(|| t.url.clone());
            let proc = procs.iter().find(|(_, k, urls, _)| k == "renderer" && urls.iter().any(|u| same(u, &page)));
            if let Some(p) = proc { used.insert(p.0); }
            rows.push(json!({
                "tab": t.id, "title": title, "icon": if t.private { String::new() } else { t.icon.clone() },
                "pid": proc.map(|p| p.0), "mem": proc.map(|p| p.3).unwrap_or(0),
                "state": if t.view.is_none() { "discarded" } else if t.suspended { "asleep" } else if t.id == self.active { "active" } else { "open" },
                "audible": t.audible,
            }));
        }
        let mut others = Vec::new();
        #[cfg(windows)]
        others.push(json!({ "kind": "app", "pid": std::process::id(), "mem": win::process_memory(std::process::id()) }));
        for (pid, kind, urls, mem) in &procs {
            if used.contains(pid) { continue; }
            let ext = urls.iter().find_map(|u| u.strip_prefix("chrome-extension://").map(|r| r.split('/').next().unwrap_or("").to_string()));
            let kind = if ext.is_some() { "extension" } else if kind == "renderer" && urls.iter().any(|u| internal_page(u).is_some() || u.starts_with("about:")) { "ui" } else { kind.as_str() };
            let name = ext.and_then(|id| extensions::installed(&extensions_dir(), &self.lang).into_iter().find(|e| e.id == id).map(|e| e.name));
            others.push(json!({ "kind": kind, "pid": pid, "mem": mem, "name": name }));
        }
        let total: u64 = procs.iter().map(|p| p.3).sum::<u64>()
            + others.iter().filter(|o| o["kind"] == "app").filter_map(|o| o["mem"].as_u64()).sum::<u64>();
        json!({ "tabs": rows, "others": others, "total": total, "time": store::now() })
    }

    /// Crée ou supprime la colonne des onglets verticaux selon le réglage.
    fn ensure_sidebar(&mut self) {
        let key = self.key;
        if !self.vertical() {
            self.sidebar = None;
            return;
        }
        if self.sidebar.is_some() {
            return;
        }
        let p = self.proxy.clone();
        let html = include_str!("sidebar.html").replace("{{I18N}}", &self.head()).replace("{{KEYS}}", &ui_keys(&self.keys_js));
        let (r, g, b) = theme::background(&self.store.lock().unwrap().settings);
        let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
            .with_bounds(rect(0.0, TABS_H + NAV_H, SIDEBAR_W, 400.0))
            .with_html(html)
            // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
            .with_drag_drop_handler(|_| true)
            .with_background_color((r, g, b, 255))
            .with_ipc_handler(move |req| {
                if !from_chrome(&req) { return; }
                let msg = req.body();
                let _ = p.send_event(UserEvent::WinCmd(key, msg.strip_prefix("key:").unwrap_or(msg).to_string()));
            });
        self.sidebar = self.host.build(builder).ok();
    }

    /// Actions sur les onglets, les groupes et la fenêtre. Renvoie Some(quitter) si la commande est traitée.
    fn tab_command(&mut self, name: &str, arg: &str) -> Option<bool> {
        let args: Vec<&str> = arg.split(',').collect();
        let id: u32 = args.first().and_then(|v| v.parse().ok()).unwrap_or(self.active);
        match name {
            "tabctx" => self.tab_menu(&args),
            "groupctx" => self.group_menu(&args),
            "tabsearch" => self.tab_search(),
            "popupclose" => self.close_popup(),
            // Le menu ⋮ se ferme après un choix ; s'il a ouvert un autre menu (Outils de la page…), celui-ci reste.
            "menuclose" => {
                if self.popup.as_ref().map(|p| p.kind == "menu").unwrap_or(false) {
                    self.close_popup();
                }
            }
            "popupsize" | "menusize" => {
                if let (Some(p), Ok(h)) = (&self.popup, arg.parse::<f64>()) {
                    // Fenêtre trop petite : le menu s'arrête au bas de la fenêtre et défile.
                    let w = &self.host.window;
                    let max = w.inner_size().to_logical::<f64>(w.scale_factor()).height - p.y - self.border() - 4.0;
                    let _ = p.view.set_bounds(rect(p.x, p.y, p.w, h.min(max.max(120.0))));
                }
            }
            "newright" => {
                let group = self.tab(id).and_then(|t| t.group);
                self.open_tab(None, false, Some(id));
                let new = self.active;
                if let Some(t) = self.tab_mut(new) { t.group = group; }
                self.normalize_tabs();
                self.sync();
            }
            "reloadtab" => {
                if let Some(Some(v)) = self.tab(id).map(|t| t.view.as_ref()) { let _ = v.reload(); }
            }
            "dup" => {
                if let Some((url, private, group, country)) = self.tab(id).map(|t| (t.url.clone(), t.private, t.group, t.country.clone())) {
                    let new = self.add_tab(url, String::new(), private, Some(id));
                    // Le pays avant l'affichage : la copie d'un onglet « autre pays » doit aussi passer par Tor.
                    if let Some(t) = self.tab_mut(new) {
                        t.group = group;
                        t.country = country;
                    }
                    self.normalize_tabs();
                    self.select(new);
                    self.save_session();
                }
            }
            "renametab" => {
                let Some(t) = self.tab(id) else { return Some(false) };
                let value = if t.custom_title.is_empty() { t.title.clone() } else { t.custom_title.clone() };
                let items = json!([{ "input": { "value": value, "cmd": format!("settitle:{id}"),
                                                "placeholder": self.tr("Nom de l'onglet (vide : titre de la page)", &[]) } }]);
                let (x, y) = self.popup_pos(&args);
                self.open_ctx("renametab", items, x, y);
            }
            "settitle" => {
                let text: String = arg.split_once(',').map(|x| x.1).unwrap_or("").trim().chars().take(60).collect();
                if let Some(t) = self.tab_mut(id) {
                    t.custom_title = text;
                }
                self.save_session();
                self.update_title();
                self.sync();
            }
            "mediacmd" => {
                let c = args.get(1).copied().unwrap_or("toggle");
                if ["toggle", "next", "prev", "pause"].contains(&c) {
                    if let Some(Some(v)) = self.tab(id).map(|t| t.view.as_ref()) {
                        let _ = v.evaluate_script(&format!("window.__lxMedia && window.__lxMedia({c:?})"));
                    }
                }
            }
            "sendtab" => {
                let Some(t) = self.tab(id) else { return Some(false) };
                if t.url.starts_with("http") && !t.private {
                    let (url, title) = (t.url.clone(), t.title.clone());
                    {
                        let mut st = self.store.lock().unwrap();
                        st.outbox.push((url, title));
                        st.save_outbox();
                    }
                    self.start_sync(false);
                    let text = self.tr("Onglet envoyé : il s'ouvrira sur ton autre PC à sa prochaine synchronisation.", &[]);
                    self.show_info(text, vec![], Some(5));
                }
            }
            "pin" => {
                if let Some(t) = self.tab_mut(id) { t.pinned = !t.pinned; }
                self.normalize_tabs();
                self.save_session();
                self.sync();
            }
            "mute" => {
                if let Some(t) = self.tab_mut(id) {
                    t.muted = !t.muted;
                    #[cfg(windows)]
                    if let Some(v) = &t.view { win::set_muted(v, t.muted); }
                    #[cfg(not(windows))]
                    if let Some(v) = &t.view { native::set_muted(v, t.muted); }
                }
                self.sync();
            }
            "newgroup" => {
                let gid = self.next_group;
                self.next_group += 1;
                let color = GROUP_COLORS[(gid as usize) % GROUP_COLORS.len()].0.to_string();
                self.groups.push(store::Group { id: gid, name: String::new(), color, collapsed: false });
                if let Some(t) = self.tab_mut(id) { t.group = Some(gid); t.pinned = false; }
                self.normalize_tabs();
                self.save_session();
                self.sync();
            }
            "togroup" => {
                let gid: Option<u32> = args.get(1).and_then(|v| v.parse().ok());
                if let (Some(gid), Some(t)) = (gid, self.tab_mut(id)) { t.group = Some(gid); t.pinned = false; }
                self.normalize_tabs();
                self.save_session();
                self.sync();
            }
            "ungroup" => {
                if let Some(t) = self.tab_mut(id) { t.group = None; }
                // L'onglet sort du groupe : on le place juste après.
                if let Some(i) = self.index_of(id) {
                    let t = self.tabs.remove(i);
                    let gid = self.tabs.get(i.saturating_sub(1)).and_then(|x| x.group);
                    let mut pos = i;
                    while pos < self.tabs.len() && gid.is_some() && self.tabs[pos].group == gid { pos += 1; }
                    self.tabs.insert(pos, t);
                }
                self.normalize_tabs();
                self.save_session();
                self.sync();
            }
            "split" => {
                if id != self.active && self.tab(id).is_some() {
                    self.split = Some((self.active, id));
                    let a = self.active;
                    self.select(a);
                }
            }
            "unsplit" => {
                self.split = None;
                let a = self.active;
                self.select(a);
            }
            "closeothers" | "closeright" => {
                let pos = self.index_of(id).unwrap_or(0);
                let ids: Vec<u32> = self
                    .tabs
                    .iter()
                    .enumerate()
                    .filter(|(i, t)| t.id != id && !t.pinned && (name == "closeothers" || *i > pos))
                    .map(|(_, t)| t.id)
                    .collect();
                if self.tab(id).is_some() { self.select(id); }
                for x in ids { self.close_tab(x); }
            }
            "groupcollapse" => {
                if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) { g.collapsed = !g.collapsed; }
                self.save_session();
                self.sync();
            }
            "grouprename" => {
                let name = arg.split_once(',').map(|(_, n)| n.trim().chars().take(40).collect::<String>()).unwrap_or_default();
                if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) { g.name = name; }
                self.save_session();
                self.sync();
            }
            "groupcolor" => {
                let color = args.get(1).copied().unwrap_or("grey");
                if GROUP_COLORS.iter().any(|c| c.0 == color) {
                    if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) { g.color = color.to_string(); }
                }
                self.save_session();
                self.sync();
            }
            "groupnewtab" => {
                let last = self.tabs.iter().filter(|t| t.group == Some(id)).next_back().map(|t| t.id);
                self.open_tab(None, false, last);
                let new = self.active;
                if let Some(t) = self.tab_mut(new) { t.group = Some(id); }
                self.normalize_tabs();
                self.sync();
            }
            "groupungroup" => {
                for t in &mut self.tabs { if t.group == Some(id) { t.group = None; } }
                self.normalize_tabs();
                self.save_session();
                self.sync();
            }
            "groupclose" => {
                let ids: Vec<u32> = self.tabs.iter().filter(|t| t.group == Some(id)).map(|t| t.id).collect();
                if ids.len() == self.tabs.len() { self.open_tab(None, false, None); }
                for x in ids { self.close_tab(x); }
            }
            "drag" => { let _ = self.host.window.drag_window(); }
            "minimize" => self.host.window.set_minimized(true),
            "maximize" => {
                let m = self.host.window.is_maximized();
                self.host.window.set_maximized(!m);
            }
            "winclose" => return Some(true),
            "resize" => {
                let dir = match arg {
                    "n" => Some(ResizeDirection::North),
                    "nw" => Some(ResizeDirection::NorthWest),
                    "ne" => Some(ResizeDirection::NorthEast),
                    _ => None,
                };
                if let Some(d) = dir { let _ = self.host.window.drag_resize_window(d); }
            }
            "pip" => {
                if let Some(Some(v)) = self.current().map(|t| t.view.as_ref()) {
                    let _ = v.evaluate_script("window.__rfPip && window.__rfPip()");
                }
            }
            "videodl" => self.video_start(),
            "videoinstall" => self.video_install(arg.parse().unwrap_or(0)),
            "videopick" => self.video_choose(arg.parse().unwrap_or(usize::MAX)),
            "pipnone" => {
                let text = self.tr("Aucune vidéo dans cette page.", &[]);
                self.show_info(text, vec![], Some(4));
            }
            "pipfail" => {
                let text = self.tr("Lance la vidéo, puis appuie sur Ctrl+Maj+P dans la page pour l'afficher dans une petite fenêtre.", &[]);
                self.show_info(text, vec![], Some(8));
            }
            "verticaltabs" => {
                {
                    let mut st = self.store.lock().unwrap();
                    st.settings.vertical_tabs = !st.settings.vertical_tabs;
                    st.save_settings();
                }
                self.ensure_sidebar();
                self.layout();
                self.sync();
            }
            _ => return None,
        }
        Some(false)
    }

    // ----- Plusieurs fenêtres -----

    /// Échange la fenêtre courante avec la fenêtre rangée `others[i]`.
    fn swap_win(&mut self, i: usize) {
        let w = &mut self.others[i];
        swap_window_fields!(self, w);
    }

    /// Exécute `f` avec la fenêtre `i` comme fenêtre courante (None : la courante).
    fn in_window<R>(&mut self, i: Option<usize>, f: impl FnOnce(&mut App) -> R) -> R {
        match i {
            None => f(self),
            Some(i) => {
                self.swap_win(i);
                let r = f(self);
                self.swap_win(i);
                r
            }
        }
    }

    fn for_all_windows(&mut self, mut f: impl FnMut(&mut App)) {
        f(self);
        for i in 0..self.others.len() {
            self.in_window(Some(i), &mut f);
        }
    }

    /// Onglets de toutes les fenêtres.
    fn all_tabs(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter().chain(self.others.iter().flat_map(|w| w.tabs.iter()))
    }

    /// Pages chargées de toutes les fenêtres.
    #[cfg(windows)]
    fn all_views(&self) -> impl Iterator<Item = &WebView> {
        self.all_tabs().filter_map(|t| t.view.as_ref())
    }

    /// Pages ouvertes dans un conteneur (chaque conteneur a son propre profil).
    fn container_views(&self) -> impl Iterator<Item = &WebView> {
        self.all_tabs().filter(|t| t.container.is_some()).filter_map(|t| t.view.as_ref())
    }

    fn any_tab(&self, f: impl Fn(&Tab) -> bool) -> bool {
        self.tabs.iter().any(&f) || self.others.iter().any(|w| w.tabs.iter().any(&f))
    }

    /// Fenêtre (None : la courante) qui contient cet onglet.
    fn window_of_tab(&self, id: u32) -> Option<usize> {
        // Page du panneau latéral : la fenêtre où ce panneau est ouvert.
        if id >= PANEL_BASE {
            let has = |views: &std::collections::HashMap<u32, WebView>| views.contains_key(&(id - PANEL_BASE));
            return if has(&self.panel_views) { None } else { self.others.iter().position(|w| has(&w.panel_views)) };
        }
        if self.tabs.iter().any(|t| t.id == id) {
            return None;
        }
        self.others.iter().position(|w| w.tabs.iter().any(|t| t.id == id))
    }

    /// Fenêtre (None : la courante) d'après son numéro ; Err si elle n'existe plus.
    fn window_of_key(&self, key: u32) -> Result<Option<usize>, ()> {
        if self.key == key {
            return Ok(None);
        }
        self.others.iter().position(|w| w.key == key).map(Some).ok_or(())
    }

    /// Événement de fenêtre (tao) : envoyé à la bonne fenêtre. Renvoie true pour quitter Lynxi.
    fn window_event(&mut self, id: tao::window::WindowId, event: WindowEvent) -> bool {
        let target = if self.host.window.id() == id {
            None
        } else {
            match self.others.iter().position(|w| w.host.window.id() == id) {
                Some(i) => Some(i),
                None => return false,
            }
        };
        // Retour sur Lynxi après le bouton panique : le son revient. Réduire une fenêtre donne la main à la
        // suivante, réduite elle aussi juste après : ce n'est pas un retour.
        if self.panic && matches!(event, WindowEvent::Focused(true) | WindowEvent::Resized(_)) {
            let window = match target {
                Some(i) => &self.others[i].host.window,
                None => &self.host.window,
            };
            if !window.is_minimized() {
                self.panic = false;
                self.for_all_windows(|w| w.panic_window(false));
            }
        }
        match event {
            // La fenêtre activée devient la fenêtre courante.
            WindowEvent::Focused(true) => {
                if let Some(i) = target {
                    self.close_popup();
                    self.close_suggest();
                    self.swap_win(i);
                }
                false
            }
            WindowEvent::CloseRequested => self.close_window(target),
            // Fin du déplacement d'une fenêtre tirée par son seul onglet : lâchée sur la barre
            // d'onglets d'une autre fenêtre, l'onglet la rejoint et la petite fenêtre se ferme.
            WindowEvent::MouseInput { state: tao::event::ElementState::Released, button: tao::event::MouseButton::Left, .. }
                if self.merge_drag.is_some() =>
            {
                let Some((key, id, since)) = self.merge_drag.take() else { return false };
                let close = self.in_window(target, |a| {
                    let dest = (a.key == key && since.elapsed() < Duration::from_secs(120)).then(|| a.drop_target(true)).flatten();
                    a.set_drop_hint(None);
                    match dest {
                        Some(dest) => a.merge_into(id, dest),
                        None => false,
                    }
                });
                if close { self.close_window(target) } else { false }
            }
            event => {
                self.in_window(target, |a| match event {
                    WindowEvent::Resized(_) => {
                        a.close_popup();
                        a.close_suggest();
                        a.layout();
                        // Agrandie ou restaurée (double-clic, Windows+↑, ancrage…) : le bouton et les
                        // bandes de redimensionnement du haut doivent suivre.
                        a.sync();
                    }
                    WindowEvent::Focused(false) => {
                        a.close_popup();
                        a.close_suggest();
                    }
                    // Fenêtre tirée par son seul onglet : la barre d'onglets visée s'allume.
                    WindowEvent::Moved(_) if a.merge_drag.map(|(k, ..)| k) == Some(a.key) => {
                        let target = a.drop_target(true);
                        a.set_drop_hint(target);
                    }
                    // Bordures de la fenêtre : redimensionnement à la souris.
                    WindowEvent::CursorMoved { position, .. } => a.update_resize_cursor(position.x, position.y),
                    WindowEvent::MouseInput { state: tao::event::ElementState::Pressed, button: tao::event::MouseButton::Left, .. } => {
                        if let Some(dir) = a.resize_dir {
                            let _ = a.host.window.drag_resize_window(dir);
                        }
                    }
                    _ => {}
                });
                false
            }
        }
    }

    /// Ferme une fenêtre (None : la courante). Renvoie true si c'était la dernière : Lynxi se ferme.
    fn close_window(&mut self, target: Option<usize>) -> bool {
        if self.quit_all || self.others.is_empty() {
            return true;
        }
        let mut w = match target {
            Some(i) => self.others.remove(i),
            None => {
                let mut w = self.others.pop().expect("au moins une autre fenêtre");
                swap_window_fields!(self, w);
                w
            }
        };
        // Ses onglets peuvent être rouverts avec Ctrl+Maj+T.
        for (i, t) in w.tabs.iter().enumerate() {
            if !t.private && !t.url.is_empty() && internal_page(&t.url) != Some("newtab") {
                self.closed.push((t.url.clone(), t.title.clone(), i, t.container));
            }
        }
        let excess = self.closed.len().saturating_sub(25);
        self.closed.drain(..excess);
        for t in &w.tabs {
            adblock::reset_count(t.id);
            video::forget_media(t.id);
            if t.private {
                self.closed_private.insert(t.id, t.country.clone());
            }
            if let Ok(mut b) = self.background_tabs.lock() { b.remove(&t.id); }
        }
        let sites = w.tabs.iter().any(|t| Self::main_profile(t) && t.url.starts_with("http"));
        // Les pages se ferment avant la fenêtre qui les contient.
        for t in &mut w.tabs { t.close_view(); }
        for (pid, v) in w.panel_views.drain() { retire(v, PANEL_BASE + pid); }
        w.tabs.clear();
        drop(w);
        if sites {
            self.schedule_sweep();
        }
        self.save_session();
        self.host.window.set_focus();
        self.layout();
        self.sync();
        false
    }

    /// Le moteur WebView2 s'est arrêté : barre d'onglets et pages sont grises, dans toutes les fenêtres. On les recrée
    /// (cela relance le moteur) et l'onglet affiché se recharge ; les autres se rechargent quand on clique dessus.
    /// Renvoie true si le moteur ne veut plus repartir : Lynxi se ferme.
    fn revive_engine(&mut self, engine: u32) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        // Chaque fenêtre signale le même arrêt : une seule fois suffit.
        if engine != ENGINE.load(Relaxed) {
            return false;
        }
        ENGINE.fetch_add(1, Relaxed);
        self.engine_stops.retain(|t| t.elapsed() < Duration::from_secs(20));
        self.engine_stops.push(Instant::now());
        #[cfg(windows)]
        win::close_popups();
        // Les vues mortes d'abord, dans toutes les fenêtres (conteneurs et « autre pays » ont leur propre moteur).
        self.for_all_windows(|a| {
            a.close_popup();
            a.close_suggest();
            a.hover = None;
            a.hover_tab = None;
            a.answer_perm(None);
            a.sidebar = None;
            a.strip = None;
            a.panel_views.clear();
            a.panel_open = None;
            a.fs_note = None;
            a.page_fullscreen = false;
            for t in a.tabs.iter_mut().filter(|t| t.container.is_none() && t.country.is_none()) {
                t.view = None;
                t.suspended = false;
                t.loading = false;
                t.audible = false;
                t.pip = false;
            }
        });
        #[cfg(windows)]
        let front = win::in_front();
        #[cfg(not(windows))]
        let front = self.host.window.is_focused();
        let html = toolbar_html(&self.head(), &ui_keys(&self.keys_js));
        let bg = theme::background(&self.store.lock().unwrap().settings);
        let mut error = None;
        // Plus de 5 arrêts en 20 secondes : inutile d'insister.
        if self.engine_stops.len() <= 5 {
            // Aucune page recréée ne prend le clavier : sa fenêtre passerait devant celle qu'on utilise.
            self.quiet_focus = true;
            self.for_all_windows(|a| {
                if error.is_some() { return; }
                // L'ancien moteur peut mettre un instant à disparaître, et empêcher le nouveau de démarrer.
                let mut tries = 0;
                let built = loop {
                    match build_toolbar(&a.host, &mut a.context, &a.engine_args, &html, bg, a.proxy.clone(), a.key, false) {
                        Err(_) if tries < 6 => {
                            tries += 1;
                            std::thread::sleep(Duration::from_millis(500));
                        }
                        r => break r,
                    }
                };
                match built {
                    Ok(t) => {
                        a.toolbar = t;
                        a.layout();
                        a.select(a.active);
                    }
                    Err(e) => error = Some(e.to_string()),
                }
            });
            self.quiet_focus = false;
            if error.is_none() {
                let text = self.tr("Le moteur d'affichage (WebView2) s'est arrêté : Lynxi l'a relancé et a rouvert tes onglets. Tu peux signaler le problème pour qu'il soit corrigé.", &[]);
                let buttons = vec![
                    (self.tr("Signaler le problème", &[]), "crashsend".to_string(), true),
                    (self.tr("Ignorer", &[]), "infoclose".to_string(), false),
                ];
                self.show_info(text, buttons, None);
                if front {
                    self.host.window.set_focus();
                    self.select(self.active);
                }
                return false;
            }
        }
        self.save_session_now();
        #[cfg(windows)]
        win::alert(&self.tr(
            "Lynxi n'arrive pas à démarrer Microsoft Edge WebView2 :\n{0}\n\nRéinstalle WebView2 depuis le site de Microsoft (« WebView2 Runtime »), puis relance Lynxi.",
            &[&error.unwrap_or_default()],
        ));
        self.quit_all = true;
        true
    }

    /// Exécute un événement dans une fenêtre ; si elle demande à se fermer, on la ferme.
    fn run_in(&mut self, target: Option<usize>, ev: UserEvent) -> bool {
        let close = self.in_window(target, |a| a.handle(ev));
        if close { self.close_window(target) } else { false }
    }

    /// Envoie un événement à la fenêtre qu'il concerne. Renvoie true pour quitter Lynxi.
    fn dispatch(&mut self, ev: UserEvent) -> bool {
        use UserEvent as E;
        let tab = match &ev {
            E::Key(id, _) | E::Load(id, ..) | E::Title(id, _) | E::NewTab(id, _) | E::PageFullscreen(id, _) | E::Icon(id, _) | E::IconAgain(id, _)
            | E::Blocked(id, _) | E::Password(id, _) | E::Audio(id, _) | E::Upgrade(id, ..) | E::NavDone(id, ..) | E::Switch(id, _)
            | E::Permission(id, ..) | E::Thumb(id, _) | E::Pdf(id, _) | E::Video(id, _) | E::Clean(id, _) | E::Danger(id, _) | E::PopupClosed(id, _) | E::TabEngineGone(id) | E::OpenLink(id, ..)
            | E::Cosmetic(id, _) | E::Picked(id, _) | E::Media(id, _) => Some(*id),
            _ => None,
        };
        if let Some(id) = tab {
            // Onglet déchargé : sa page qui se ferme (voir win::retire) ne change plus son adresse ni son titre.
            let closing = matches!(ev, E::Load(..) | E::Title(..) | E::Icon(..) | E::IconAgain(..) | E::NavDone(..) | E::Audio(..) | E::Media(..) | E::Blocked(..));
            if closing && self.all_tabs().any(|t| t.id == id && t.view.is_none()) {
                return false;
            }
            let target = self.window_of_tab(id);
            return self.run_in(target, ev);
        }
        match ev {
            E::WinCmd(key, cmd) => match self.window_of_key(key) {
                Ok(target) => self.run_in(target, E::Toolbar(cmd)),
                Err(()) => false, // fenêtre déjà fermée
            },
            E::Open(urls, launch) => {
                use instance::Launch;
                let w = &self.host.window;
                w.set_visible(true);
                w.set_minimized(false);
                w.set_focus();
                match launch {
                    Launch::Private => self.win_reqs.push(WinReq::Urls(urls, true)),
                    Launch::Window => self.win_reqs.push(WinReq::Urls(urls, false)),
                    // « Nouvel onglet » : dans la dernière fenêtre utilisée.
                    Launch::Tab if urls.is_empty() => self.open_tab(None, false, None),
                    // Icône recliquée (sans adresse) : nouvelle fenêtre, comme Chrome.
                    Launch::Default if urls.is_empty() => self.win_reqs.push(WinReq::Urls(urls, false)),
                    Launch::Tab | Launch::Default => {
                        for u in urls {
                            self.open_tab(Some(u), false, None);
                        }
                    }
                }
                false
            }
            // Ce qui change l'apparence ou les données communes : toutes les fenêtres.
            E::Refresh | E::Downloads | E::Tor(..) | E::ExtList(_) | E::ExtChanged => {
                self.for_all_windows(|a| {
                    a.handle(ev.clone());
                });
                false
            }
            // Bouton panique : son coupé et fenêtres réduites ; un deuxième appui (ou le retour sur Lynxi) remet le son.
            E::Action(ref a) if a.starts_with("panic:") => {
                self.panic = !self.panic;
                let on = self.panic;
                self.for_all_windows(|w| w.panic_window(on));
                false
            }
            E::Action(ref a) if ["refresh", "language", "keys", "profilechanged"].contains(&a.split(':').next().unwrap_or("")) => {
                self.for_all_windows(|w| {
                    w.handle(ev.clone());
                });
                // Menu de l'icône dans la barre des tâches : dans la nouvelle langue.
                #[cfg(windows)]
                if matches!(ev, E::Action(ref a) if a.split(':').next() == Some("language")) {
                    win::set_jump_list(&self.lang);
                }
                false
            }
            ev => self.run_in(None, ev),
        }
    }

    /// Retire un onglet de la fenêtre courante sans le fermer (pour le mettre dans une autre fenêtre).
    fn detach_tab(&mut self, id: u32) -> Option<Tab> {
        if self.tabs.len() < 2 {
            return None;
        }
        let i = self.index_of(id)?;
        if self.split.map(|(a, b)| a == id || b == id).unwrap_or(false) {
            self.split = None;
        }
        let mut tab = self.tabs.remove(i);
        tab.group = None;
        if self.active == id {
            let next = self.tabs[i.min(self.tabs.len() - 1)].id;
            self.select(next);
        } else {
            self.layout();
            self.sync();
        }
        Some(tab)
    }

    /// Fenêtre (autre que la courante) dont la barre d'onglets ou d'adresse est sous la souris :
    /// un onglet lâché là y est rattaché.
    /// `moving` : la fenêtre courante est celle qu'on déplace (elle ne cache donc rien).
    /// (Windows seulement : ailleurs, le menu de l'onglet « Déplacer vers la fenêtre … » sert à ça.)
    #[cfg(windows)]
    fn drop_target(&self, moving: bool) -> Option<u32> {
        use tao::platform::windows::WindowExtWindows;
        let cursor = self.host.window.cursor_position().ok()?;
        let skip = if moving { self.host.window.hwnd() } else { 0 };
        self.others.iter().find_map(|w| {
            let win = &w.host.window;
            if !win.is_visible() || win.is_minimized() {
                return None;
            }
            let pos = win.inner_position().ok()?;
            let size = win.inner_size();
            let band = (TABS_H + NAV_H) * win.scale_factor();
            let (x, y) = (cursor.x - pos.x as f64, cursor.y - pos.y as f64);
            let over = x >= 0.0 && x < size.width as f64 && y >= 0.0 && y < band;
            // Pas une fenêtre cachée derrière une autre (la fenêtre qu'on déplace mise à part).
            (over && win::visible_at(win.hwnd(), skip, cursor.x as i32, cursor.y as i32)).then_some(w.key)
        })
    }

    #[cfg(not(windows))]
    fn drop_target(&self, _moving: bool) -> Option<u32> {
        None
    }

    /// Met en surbrillance la barre d'onglets de cette fenêtre (None : aucune).
    fn set_drop_hint(&mut self, key: Option<u32>) {
        if self.drop_hint == key {
            return;
        }
        for (k, on) in [(self.drop_hint, false), (key, true)] {
            let Some(k) = k else { continue };
            let toolbar = if k == self.key { Some(&self.toolbar) } else { self.others.iter().find(|w| w.key == k).map(|w| &w.toolbar) };
            if let Some(t) = toolbar {
                let _ = t.evaluate_script(&format!("dropHint({on})"));
            }
        }
        self.drop_hint = key;
    }

    /// Met l'onglet `id` de la fenêtre courante au bout de la fenêtre `dest`, qui passe au premier
    /// plan. Renvoie true si la fenêtre courante n'a plus d'onglet (elle doit se fermer).
    fn merge_into(&mut self, id: u32, dest: u32) -> bool {
        self.set_drop_hint(None);
        let Ok(Some(d)) = self.window_of_key(dest) else { return false };
        let Some(i) = self.index_of(id) else { return false };
        if self.split.map(|(a, b)| a == id || b == id).unwrap_or(false) {
            self.split = None;
        }
        self.hide_hover();
        self.close_popup();
        self.close_suggest();
        let mut tab = self.tabs.remove(i);
        tab.group = None;
        let empty = self.tabs.is_empty();
        if !empty {
            if self.active == id {
                let next = self.tabs[i.min(self.tabs.len() - 1)].id;
                self.select(next);
            } else {
                self.layout();
                self.sync();
            }
        }
        self.in_window(Some(d), |a| {
            if let Some(v) = &tab.view {
                a.host.adopt(v);
            }
            let id = tab.id;
            a.tabs.push(tab);
            a.select(id);
        });
        self.focus_key = Some(dest);
        self.save_session();
        empty
    }

    /// Met une fenêtre au premier plan.
    fn focus_window(&mut self, key: u32) {
        let w = match self.window_of_key(key) {
            Ok(None) => &self.host.window,
            Ok(Some(i)) => &self.others[i].host.window,
            Err(()) => return,
        };
        w.set_minimized(false);
        w.set_focus();
    }

    /// Crée une fenêtre (nouvelle, avec un onglet détaché, ou restaurée).
    fn open_window(&mut self, target: &tao::event_loop::EventLoopWindowTarget<UserEvent>, req: WinReq) {
        let moved = match &req {
            WinReq::Move(id) => match self.detach_tab(*id) {
                Some(t) => Some(t),
                None => return,
            },
            _ => None,
        };
        let restore_tab = |app: &mut App, t: Tab| {
            app.tabs.push(t);
        };
        let Some(host) = build_host(target, Some(&self.host.window)) else {
            if let Some(t) = moved { restore_tab(self, t); self.sync(); }
            return;
        };
        let bg = theme::background(&self.store.lock().unwrap().settings);
        host.window.set_background_color(Some((bg.0, bg.1, bg.2, 255)));
        let key = self.next_key;
        let html = toolbar_html(&self.head(), &ui_keys(&self.keys_js));
        let Ok(toolbar) = build_toolbar(&host, &mut self.context, &self.engine_args, &html, bg, self.proxy.clone(), key, true) else {
            if let Some(t) = moved { restore_tab(self, t); self.sync(); }
            return;
        };
        self.next_key += 1;
        {
            // Filet de sécurité : la fenêtre s'affiche même si la barre d'outils tarde à répondre.
            let p = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                let _ = p.send_event(UserEvent::WinCmd(key, "show".into()));
            });
        }
        self.close_popup();
        self.close_suggest();
        let mut w = Win::new(key, host, toolbar);
        swap_window_fields!(self, w);
        self.others.push(w);
        self.layout();
        match req {
            WinReq::Move(_) => {
                if let Some(t) = moved {
                    if let Some(v) = &t.view {
                        self.host.adopt(v);
                    }
                    let id = t.id;
                    self.tabs.push(t);
                    self.select(id);
                }
            }
            WinReq::Urls(urls, private) => {
                if urls.is_empty() {
                    self.open_tab(None, private, None);
                }
                for u in urls {
                    self.open_tab(Some(u), private, None);
                }
            }
            WinReq::Restore(sw) => {
                self.groups = sw.groups.clone();
                self.next_group = self.groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
                for t in &sw.tabs {
                    let id = self.add_tab(migrate_url(&t.url), t.title.clone(), false, None);
                    if let Some(tab) = self.tab_mut(id) {
                        tab.pinned = t.pinned;
                        tab.group = t.group;
                        tab.container = t.container;
                        tab.custom_title = t.custom_title.clone();
                        if t.seen > 0 { tab.last_seen = t.seen; }
                        tab.resume = t.resume.map(|(p, paused)| (tab.url.clone(), p, paused));
                    }
                }
                self.groups.retain(|g| sw.tabs.iter().any(|t| t.group == Some(g.id)));
                if self.tabs.is_empty() {
                    self.open_tab(None, false, None);
                } else {
                    let id = self.tabs[sw.active.min(self.tabs.len() - 1)].id;
                    self.select(id);
                }
            }
        }
        self.save_session();
    }

    /// Limiteur de mémoire : au-delà de la limite, les onglets inutilisés depuis le plus longtemps
    /// sont déchargés (ils se rechargent au clic), dans toutes les fenêtres.
    fn limit_memory(&mut self, procs: &[(u32, String, Vec<String>, u64)]) {
        let limit = self.store.lock().unwrap().settings.ram_limit_mb as u64 * 1_048_576;
        if limit == 0 {
            return;
        }
        let mut total: u64 = procs.iter().map(|p| p.3).sum();
        #[cfg(windows)]
        {
            total += win::process_memory(std::process::id());
        }
        if total <= limit {
            return;
        }
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        // Mémoire d'un onglet : celle de son processus, partagée entre les pages qu'il affiche.
        let mem_of = |t: &Tab| -> u64 {
            let page = t.view.as_ref().and_then(|v| v.url().ok()).unwrap_or_else(|| t.url.clone());
            procs
                .iter()
                .find(|(_, k, urls, _)| k == "renderer" && urls.iter().any(|u| same(u, &page)))
                .map(|(_, _, urls, m)| m / urls.len().max(1) as u64)
                .unwrap_or(0)
        };
        // Candidats : (fenêtre, onglet, caché depuis, mémoire), des plus anciens aux plus récents.
        let mut cands: Vec<(Option<usize>, u32, Instant, u64)> = Vec::new();
        let windows = std::iter::once((None, &self.tabs, self.active, self.split))
            .chain(self.others.iter().enumerate().map(|(i, w)| (Some(i), &w.tabs, w.active, w.split)));
        for (w, tabs, active, split) in windows {
            for t in tabs {
                let busy = t.id == active || t.audible || t.pip || t.view.is_none() || split.map(|(a, b)| a == t.id || b == t.id).unwrap_or(false);
                if let (false, Some(since)) = (busy, t.hidden_since) {
                    cands.push((w, t.id, since, mem_of(t)));
                }
            }
        }
        cands.sort_by_key(|c| c.2);
        let target = limit * 9 / 10;
        for (w, id, _, mem) in cands {
            if total <= target {
                break;
            }
            let tabs = match w {
                None => &mut self.tabs,
                Some(i) => &mut self.others[i].tabs,
            };
            if let Some(t) = tabs.iter_mut().find(|t| t.id == id) {
                t.close_view();
                t.suspended = false;
                t.loading = false;
            }
            // Mémoire inconnue (processus partagé…) : on compte une estimation prudente.
            total = total.saturating_sub(if mem > 0 { mem } else { 80 * 1_048_576 });
        }
    }

    /// La page a changé d'adresse sans se recharger (YouTube, sites « une page »…) : l'onglet retient la
    /// nouvelle adresse, pour la barre d'adresse et pour rouvrir la bonne page s'il est déchargé.
    /// Une page ne peut annoncer qu'une adresse de sa propre origine (comme avec history.pushState).
    fn page_moved(&mut self, id: u32, url: &str) {
        let Some(t) = self.tab_mut(id) else { return };
        let Some(real) = t.view.as_ref().and_then(|v| v.url().ok()) else { return };
        if !accel::same_origin(url, &real) || t.url == url {
            return;
        }
        t.url = url.to_string();
        if !t.private {
            self.save_session();
        }
        if id == self.active {
            self.sync();
        }
    }

    /// Position de lecture signalée par la page (voir MEDIA_JS), gardée pour la reprise.
    fn media_position(&mut self, id: u32, msg: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else { return };
        let (Some(url), Some(pos)) = (v["u"].as_str(), v["t"].as_f64()) else { return };
        let paused = v["p"].as_bool() == Some(true);
        let Some(t) = self.tab_mut(id) else { return };
        if !pos.is_finite() || !(0.0..1e7).contains(&pos) || !accel::same_origin(url, &t.url) {
            return;
        }
        // Tout au début : rien à reprendre.
        t.resume = (pos >= 5.0).then(|| (url.to_string(), pos, paused));
        if !t.private {
            self.save_session();
        }
    }

    /// Met en veille les onglets cachés depuis trop longtemps.
    fn sleep_tick(&mut self) {
        // Déchargement complet : la page est fermée et sera rechargée au prochain clic.
        let discard = self.store.lock().unwrap().settings.discard_minutes;
        if discard > 0 {
            let limit = Duration::from_secs(discard as u64 * 60);
            let split = self.split;
            for t in &mut self.tabs {
                let keep = t.id == self.active || t.audible || t.pip || t.view.is_none()
                    || split.map(|(a, b)| a == t.id || b == t.id).unwrap_or(false);
                if !keep && t.hidden_since.map(|h| h.elapsed() >= limit).unwrap_or(false) {
                    t.close_view();
                    t.suspended = false;
                    t.loading = false;
                }
            }
        }
        // Rangement des onglets oubliés : fermés et gardés dans la recherche d'onglets.
        let hours = self.store.lock().unwrap().settings.archive_hours;
        if hours > 0 {
            let now = store::now();
            let split = self.split;
            let old: Vec<u32> = self.tabs.iter().filter(|t| {
                !t.pinned && !t.audible && !t.pip && !t.private && t.id != self.active && t.url.starts_with("http")
                    && !split.map(|(a, b)| a == t.id || b == t.id).unwrap_or(false)
                    && now.saturating_sub(t.last_seen) >= hours as u64 * 3600
            }).map(|t| t.id).collect();
            for id in old {
                if self.tabs.len() <= 1 {
                    break;
                }
                if let Some(t) = self.tab(id) {
                    let title = if t.custom_title.is_empty() { t.title.clone() } else { t.custom_title.clone() };
                    self.store.lock().unwrap().archive_tab(&t.url, &title, &t.icon, t.container);
                }
                self.close_tab(id);
            }
        }
        // Économie de batterie : sur batterie, mise en veille au bout de 2 minutes.
        let (minutes, saver, notifying) = {
            let st = self.store.lock().unwrap();
            let notifying: Vec<String> =
                st.settings.site_perms.iter().filter(|p| p.allow && p.kind == "notifications").map(|p| p.origin.clone()).collect();
            (st.settings.sleep_minutes, st.settings.battery_saver, notifying)
        };
        let battery = saver && on_battery();
        let minutes = if battery { if minutes == 0 { 2 } else { minutes.min(2) } } else { minutes };
        if minutes == 0 {
            return;
        }
        for t in &mut self.tabs {
            if t.suspended || t.pip || t.id == self.active {
                continue;
            }
            // Site autorisé à envoyer des notifications (messagerie…) : endormi, il n'en enverrait plus. Il a 10 minutes.
            let notifies = !battery && passwords::origin_of(&t.url).is_some_and(|o| notifying.contains(&o));
            let limit = Duration::from_secs(if notifies { minutes.max(10) } else { minutes } as u64 * 60);
            if t.hidden_since.map(|h| h.elapsed() >= limit).unwrap_or(false) {
                #[cfg(windows)]
                {
                    t.suspended = t.view.as_ref().map(win::try_suspend).unwrap_or(false);
                }
                #[cfg(not(windows))]
                {
                    t.suspended = true;
                }
            }
        }
    }

    /// Une page vient de prendre tout l'écran : Lynxi dit laquelle et comment en sortir, par-dessus elle. Sans cet avis,
    /// un site piégé peut dessiner une fausse barre d'adresse à la place de celle de Lynxi (« BitB », CVE-2025-1018).
    fn fullscreen_note(&mut self, on: bool) {
        self.fs_note = None;
        let host = self.current().filter(|t| t.url.starts_with("http")).map(|t| adblock::host_of(&display_url(&t.url))).unwrap_or_default();
        if !on || host.is_empty() {
            return;
        }
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let html = format!(
            "<!DOCTYPE html><meta charset=utf-8><style>*{{margin:0}}html,body{{height:100%;overflow:hidden;background:#1d1d1f}}\
             body{{display:flex;align-items:center;justify-content:center;gap:14px;color:#fff;font:15px system-ui,'Segoe UI',sans-serif;\
             border:1px solid #55555a;box-sizing:border-box;white-space:nowrap;user-select:none}}span{{color:#b9b9be}}</style>\
             <b dir=auto>{}</b><span dir=auto>{}</span>",
            esc(&self.tr("{0} est en plein écran", &[&shown_host(&host)])),
            esc(&self.tr("Échap pour quitter", &[])),
        );
        let scale = self.host.window.scale_factor();
        let width = self.host.window.current_monitor().map(|m| m.size().to_logical::<f64>(scale).width).unwrap_or(1280.0);
        let w = 640.0_f64.min(width);
        let builder = with_engine_options(WebViewBuilder::new_with_web_context(&mut self.context), &self.engine_args)
            .with_bounds(rect((width - w) / 2.0, 24.0, w, 52.0))
            .with_html(html)
            // Lien ou fichier glissé dessus : ignoré (la vue ne doit jamais quitter son HTML).
            .with_drag_drop_handler(|_| true)
            .with_background_color((29, 29, 31, 255))
            .with_focused(false);
        let Ok(view) = self.host.build(builder) else { return };
        self.info_seq += 1;
        self.fs_note = Some((self.info_seq, view));
        let (key, p, end) = (self.key, self.proxy.clone(), format!("fsnoteend:{}", self.info_seq));
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(5));
            let _ = p.send_event(UserEvent::WinCmd(key, end));
        });
    }

    fn set_fullscreen(&mut self, on: bool) {
        self.fullscreen = on;
        let fs = (self.fullscreen || self.page_fullscreen).then_some(Fullscreen::Borderless(None));
        self.host.window.set_fullscreen(fs);
        self.layout();
    }

    fn set_find(&mut self, open: bool) {
        self.find_open = open;
        self.layout();
        if open {
            let _ = self.toolbar.focus();
            let _ = self.toolbar.evaluate_script("openFind()");
        } else if let Some(t) = self.current() {
            if let Some(v) = &t.view { let _ = v.evaluate_script("getSelection().removeAllRanges()"); }
            if let Some(v) = &t.view { let _ = v.focus(); }
        }
        self.sync();
    }

    fn find(&self, text: &str, backwards: bool, restart: bool) {
        let Some(t) = self.current() else { return };
        let js = format!(
            "(function(t){{ if ({restart}) getSelection().removeAllRanges(); return t ? window.find(t, false, {backwards}, true, false, true, false) : true; }})({})",
            js_str(text)
        );
        let p = self.proxy.clone();
        let Some(v) = &t.view else { return };
        let _ = v.evaluate_script_with_callback(&js, move |r| {
            let _ = p.send_event(UserEvent::FindResult(r.trim() != "false"));
        });
    }

    fn navigate(&mut self, input: &str) {
        let engine = self.engine();
        let target = resolve_input(input, engine);
        self.close_suggest();
        if target.is_empty() {
            return;
        }
        let target = self.vet(self.active, target);
        if let Some(t) = self.current() {
            adblock::expect_navigation(t.id);
            self.go(self.active, &target);
            if let Some(v) = self.current().and_then(|t| t.view.as_ref()) { let _ = v.focus(); }
        }
    }

    /// Script de tête des pages de l'interface (langue + thème).
    fn head(&self) -> String {
        theme::head(&self.store.lock().unwrap().settings)
    }

    fn engine(&self) -> &'static Engine {
        let id = self.store.lock().unwrap().settings.engine.clone();
        ENGINES.iter().find(|e| e.id == id).unwrap_or(&ENGINES[0])
    }

    /// Traite un événement. Renvoie true pour quitter.
    fn handle(&mut self, ev: UserEvent) -> bool {
        match ev {
            UserEvent::Toolbar(cmd) => return self.command(&cmd),
            UserEvent::Update(res, manual) => match res {
                Ok(Some(u)) => {
                    let text = self.tr("Lynxi {0} est disponible.", &[&u.version]);
                    let buttons = vec![
                        (self.tr("Mettre à jour", &[]), "updatenow".to_string(), true),
                        (self.tr("Nouveautés", &[]), "updatenotes".to_string(), false),
                        (self.tr("Plus tard", &[]), "infoclose".to_string(), false),
                    ];
                    self.pending_update = Some(u);
                    self.show_info(text, buttons, None);
                }
                Ok(None) => {
                    if manual {
                        let text = self.tr("Lynxi est à jour.", &[]);
                        self.show_info(text, vec![], Some(5));
                    }
                }
                Err(e) => {
                    if manual {
                        let text = self.tr("Impossible de vérifier les mises à jour : {0}", &[&errors::friendly(&self.lang, &e)]);
                        self.show_info(text, vec![], Some(10));
                    }
                }
            },
            UserEvent::ImportCookies(list) => {
                let list = std::mem::take(&mut *list.lock().unwrap());
                #[cfg(windows)]
                let (added, failed) = win::add_cookies(&self.toolbar, &list);
                #[cfg(not(windows))]
                let (added, failed) = (0, list.len());
                let sites = list.iter().map(|c| c.site()).collect::<std::collections::HashSet<_>>().len();
                // Les valeurs sont effacées de la mémoire ici (voir cookies::Cookie).
                drop(list);
                *cookies::STATUS.lock().unwrap() = Some(serde_json::json!({ "added": added, "failed": failed, "sites": sites }));
            }
            UserEvent::UpdateReady(res) => {
                match res.and_then(|path| update::install(&path)) {
                    // L'installateur remplace Lynxi puis le relance : on ferme tout proprement.
                    Ok(()) => {
                        self.quit_all = true;
                        return true;
                    }
                    Err(e) => {
                        let text = self.tr("La mise à jour a échoué : {0}", &[&errors::friendly(&self.lang, &e)]);
                        self.show_info(text, vec![], Some(10));
                    }
                }
            }
            // Normalement aiguillés par `dispatch` avant d'arriver ici.
            UserEvent::WinCmd(_, cmd) => return self.command(&cmd),
            UserEvent::Open(..) => {}
            UserEvent::Key(id, cmd) => {
                if let Some(u) = cmd.strip_prefix("loc:") {
                    self.page_moved(id, u);
                    return false;
                }
                if let Some(m) = cmd.strip_prefix("videopost:") {
                    if id == self.active {
                        self.video_post(m);
                    }
                    return false;
                }
                if let Some(m) = cmd.strip_prefix("pos:") {
                    self.media_position(id, m);
                    return false;
                }
                if cmd == "loc" {
                    if let Some(t) = self.tab_mut(id) {
                        if let Some(Ok(u)) = t.view.as_ref().map(|v| v.url()) {
                            t.url = u;
                        }
                    }
                    if id == self.active {
                        self.sync();
                    }
                    return false;
                }
                if cmd == "banner" {
                    self.store.lock().unwrap().record_banner();
                    return false;
                }
                if cmd == "pipon" || cmd == "pipoff" {
                    if let Some(t) = self.tab_mut(id) { t.pip = cmd == "pipon"; }
                    return false;
                }
                if cmd == "focused" && self.popup.as_ref().map(|p| p.kind == "extpopup").unwrap_or(false) {
                    self.close_popup();
                }
                if cmd == "focused" {
                    // Écran partagé : le côté cliqué devient l'onglet actif.
                    if id != self.active && self.split.map(|(a, b)| a == id || b == id).unwrap_or(false) {
                        self.active = id;
                        self.update_title();
                        self.sync();
                    }
                    return false;
                }
                if let Some(prefs) = cmd.strip_prefix("readerprefs:") {
                    if let Some((t, s)) = prefs.split_once(':') {
                        let mut st = self.store.lock().unwrap();
                        st.settings.reader_theme = t.to_string();
                        st.settings.reader_size = s.parse().unwrap_or(20).clamp(14, 32);
                        st.save_settings();
                    }
                    return false;
                }
                if id == self.active {
                    return self.command(&cmd);
                }
            }
            UserEvent::Load(id, started, url) => {
                let site_zoom = {
                    let host = adblock::host_of(&url);
                    self.store.lock().unwrap().settings.site_zoom.get(&host).copied().unwrap_or(1.0)
                };
                // Site visité (profil principal) : ses données pourront être effacées une fois fermé.
                if url.starts_with("http") && self.tab(id).map(Self::main_profile).unwrap_or(false) {
                    let host = adblock::host_of(&url);
                    if started {
                        // On quitte un site pour un autre : l'ancien sera peut-être à effacer.
                        let prev = self.tab(id).map(|t| adblock::host_of(&t.url)).unwrap_or_default();
                        if adblock::base_domain(&prev) != adblock::base_domain(&host) {
                            self.schedule_sweep();
                        }
                    } else {
                        self.sweep_origins.insert(format!("{}://{host}", url.split("://").next().unwrap_or("https")));
                    }
                }
                #[cfg(not(windows))]
                if started {
                    let ads = self.store.lock().unwrap().adblock_on(&adblock::host_of(&url));
                    if let Some(v) = self.view_of(id) {
                        native::apply_rules(v, ads);
                        #[cfg(target_os = "macos")]
                        mac::set_page_background(v, internal_page(&url).is_none());
                    }
                }
                // La page qui demandait une autorisation est partie : la réponse irait à la suivante.
                if started && self.pending_perm.as_ref().is_some_and(|p| p.tab == id) {
                    self.close_info();
                }
                let Some(t) = self.tab_mut(id) else { return false };
                t.loading = started;
                if adblock::host_of(&t.url) != adblock::host_of(&url) {
                    t.icon.clear();
                    // Nouveau site : son zoom retenu (ou 100 %).
                    if !t.private {
                        t.zoom = site_zoom;
                    }
                }
                t.url = url.clone();
                if started {
                    t.title.clear();
                } else {
                    // Le zoom est conservé d'une page à l'autre dans l'onglet.
                    if let Some(v) = &t.view { let _ = v.zoom(t.zoom); }
                    // Page rechargée : même titre, donc WebView2 ne l'annonce pas une deuxième fois.
                    #[cfg(windows)]
                    if let (true, Some(v)) = (t.title.is_empty(), &t.view) {
                        t.title = win::page_title(v);
                    }
                }
                let record = !started && !t.private && url.starts_with("http") && internal_page(&url).is_none();
                let title = t.title.clone();
                if record {
                    self.store.lock().unwrap().add_visit(&url, &title);
                }
                if !started {
                    // Onglet déchargé puis rechargé : la vidéo reprend où on l'avait laissée.
                    if let Some(t) = self.tab_mut(id) {
                        if let (Some((pos, paused)), Some(v)) = (t.seek_on_load.take(), t.view.as_ref()) {
                            let js = RESUME_JS.replace("__POS__", &pos.to_string()).replace("__PAUSED__", &paused.to_string());
                            let _ = v.evaluate_script(&js);
                        }
                    }
                    // YouTube : saute les pubs vidéo si le bloqueur est actif sur ce site.
                    let host = adblock::host_of(&url);
                    let yt = (host == "youtube.com" || host.ends_with(".youtube.com"))
                        && self.store.lock().unwrap().adblock_on(&host);
                    if yt && !measuring_without("youtube") {
                        if let Some(Some(v)) = self.tab(id).map(|t| t.view.as_ref()) {
                            let _ = v.evaluate_script(adblock::YOUTUBE_JS);
                        }
                    }
                    self.save_session();
                    if id == self.active {
                        self.capture_thumb(id);
                    }
                    // Site toujours en mode lecture.
                    let reader = url.starts_with("http") && {
                        let host = adblock::host_of(&url);
                        self.store.lock().unwrap().settings.reader_sites.contains(&host)
                    };
                    if reader {
                        self.run_reader(id, "auto");
                    }
                    // Recherche dans le texte des pages : le texte de la page est gardé dans l'index local.
                    if record && self.store.lock().unwrap().settings.history_fts {
                        self.index_page(id, &url);
                    }
                } else if let Some(t) = self.tab_mut(id) {
                    t.media = None;
                }
                if id == self.active {
                    self.update_title();
                }
                self.sync();
            }
            UserEvent::Title(id, title) => {
                let Some(t) = self.tab_mut(id) else { return false };
                t.title = title.clone();
                let (url, private) = (t.url.clone(), t.private);
                if !private && url.starts_with("http") && !title.is_empty() {
                    self.store.lock().unwrap().set_visit_title(&url, &title);
                    self.save_session();
                }
                if id == self.active {
                    self.update_title();
                }
                self.sync();
            }
            UserEvent::Switch(id, url) => {
                if id >= PANEL_BASE {
                    // Lien cliqué dans la liste de lecture ou les notes du panneau : dans un onglet.
                    if self.may_open(id, &url) && !own_view(&url) {
                        self.open_tab(Some(url), false, Some(self.active));
                    }
                } else if self.may_open(id, &url) {
                    adblock::expect_navigation(id);
                    self.go(id, &url);
                }
            }
            UserEvent::IconAgain(id, tries) => {
                #[cfg(windows)]
                if let Some(v) = self.view_of(id) { win::icon_again(v, id, tries, &self.proxy); }
                #[cfg(not(windows))]
                let _ = (id, tries);
                return false;
            }
            UserEvent::EngineUpdated => {
                let text = self.tr("Le moteur web a reçu une mise à jour de sécurité : ferme puis rouvre Lynxi pour en profiter.", &[]);
                let ok = (self.tr("J'ai compris", &[]), "infoclose".to_string(), true);
                self.show_info(text, vec![ok], None);
            }
            UserEvent::NewTab(opener, url) => {
                if !self.may_open(opener, &url) {
                    return false;
                }
                let lower = url.to_ascii_lowercase();
                if !openable(&url) && !url.is_empty() && lower != "about:blank" {
                    return false;
                }
                // Onglet d'origine déjà fermé : on ne sait plus s'il était privé ou « autre pays », donc rien n'est ouvert.
                if opener < PANEL_BASE && self.tab(opener).is_none() {
                    return false;
                }
                // Bloqueur : une page ne peut pas ouvrir de pub dans un nouvel onglet (pop-unders des sites
                // de streaming), ni d'onglet vide (elle n'en reçoit jamais la référence : il resterait vide).
                let page_host = if opener >= PANEL_BASE {
                    let pid = opener - PANEL_BASE;
                    self.store.lock().unwrap().settings.panels.iter().find(|p| p.id == pid).map(|p| adblock::host_of(&p.url))
                } else {
                    self.tab(opener).filter(|t| t.url.starts_with("http")).map(|t| adblock::host_of(&t.url))
                };
                if let Some(page_host) = page_host.filter(|h| self.store.lock().unwrap().adblock_on(h)) {
                    let target_host = adblock::host_of(&url);
                    let blank = url.is_empty() || lower == "about:blank";
                    if blank || adblock::blocks_page(&target_host, &page_host) {
                        if !blank {
                            self.store.lock().unwrap().record_block(&target_host);
                        }
                        if opener < PANEL_BASE {
                            let n = adblock::count_block(opener);
                            if let Some(t) = self.tab_mut(opener) {
                                t.blocked = n;
                            }
                            if opener == self.active {
                                self.sync();
                            }
                        }
                        return false;
                    }
                }
                let target = if url.is_empty() || lower == "about:blank" { internal_url("newtab") } else { url };
                self.open_from(opener, target, false);
            }
            // Choisi par l'utilisateur dans le menu du clic droit : le bloqueur de pop-ups n'a pas à s'en mêler.
            UserEvent::OpenLink(opener, url, window) => {
                if openable(&url) && self.may_open(opener, &url) {
                    self.open_from(opener, url, window);
                }
            }
            UserEvent::ExtLink(url) => {
                self.close_popup();
                self.open_tab(Some(url), false, Some(self.active));
            }
            UserEvent::PageFullscreen(id, on) => {
                if id == self.active {
                    self.page_fullscreen = on;
                    self.set_fullscreen(self.fullscreen);
                    self.fullscreen_note(on);
                }
            }
            UserEvent::FindResult(found) => {
                let _ = self.toolbar.evaluate_script(&format!("findResult({found})"));
            }
            UserEvent::Downloads => {
                self.sync();
                self.refresh_downloads_pages();
            }
            UserEvent::Refresh => self.sync(),
            UserEvent::Icon(id, icon) => {
                if id >= PANEL_BASE {
                    // Icône d'un site du panneau : on la garde pour la barre.
                    let mut st = self.store.lock().unwrap();
                    if let Some(p) = st.settings.panels.iter_mut().find(|p| p.id == id - PANEL_BASE) {
                        if p.icon != icon && !icon.starts_with("data:") && image_ok(&p.url, &icon) {
                            p.icon = icon;
                            st.save_settings();
                            drop(st);
                            self.sync_panels();
                        }
                    }
                    return false;
                }
                // Logo du site : retenu aussi pour ses favoris (barre de favoris, page d'accueil).
                let page = self.tab(id).filter(|t| !t.private && t.url.starts_with("http")).map(|t| t.url.clone());
                if let Some(url) = page.filter(|p| image_ok(p, &icon)) {
                    if icon.starts_with("http") && self.store.lock().unwrap().set_bookmark_icon(&url, &icon) {
                        self.bar_sent.set(0);
                    }
                }
                // Sous Windows, le logo de l'onglet arrive tout fait du moteur (win::send_icon) : l'interface n'a rien à
                // demander au site, qui verrait sinon passer les cookies d'un autre conteneur.
                if cfg!(windows) && !icon.starts_with("data:image/png;base64,") {
                    return false;
                }
                if let Some(t) = self.tab_mut(id) {
                    t.icon = icon;
                }
                self.sync();
            }
            UserEvent::Blocked(id, n) => {
                if let Some(t) = self.tab_mut(id) {
                    t.blocked = n;
                }
                if id == self.active {
                    self.sync();
                }
            }
            UserEvent::Password(id, msg) => self.password_event(id, &msg),
            UserEvent::Screenshot(res) => match res {
                Ok(path) => {
                    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let text = self.tr("Capture enregistrée : {0}", &[&name]);
                    let buttons = vec![
                        (self.tr("Ouvrir", &[]), format!("openfile:{path}"), true),
                        (self.tr("Afficher dans le dossier", &[]), format!("showfile:{path}"), false),
                    ];
                    self.show_info(text, buttons, Some(12));
                }
                Err(e) => {
                    let text = self.tr("La capture a échoué : {0}", &[&e]);
                    self.show_info(text, vec![], Some(8));
                }
            },
            UserEvent::Reader(r) => {
                if r.contains("none") && !r.contains("auto") {
                    let text = self.tr("Le mode lecture n'est pas disponible sur cette page.", &[]);
                    self.show_info(text, vec![], Some(5));
                }
            }
            UserEvent::Remote(gen, list) => {
                if gen == self.suggest_gen && self.suggest_view.is_some() {
                    self.remote = list;
                    let sel = self.suggest_sel;
                    self.build_suggestions();
                    self.suggest_sel = sel.filter(|i| *i < self.suggestions.len());
                    self.show_suggest();
                }
            }
            UserEvent::Action(a) => self.page_action(&a),
            UserEvent::Upgrade(id, http, https) => {
                let slot = self.upgraded_mut(id);
                let tries = slot.as_ref().and_then(|u| u.as_ref()).filter(|u| u.0 == http).map_or(1, |u| u.1.saturating_add(1));
                // Le site renvoie en boucle de HTTPS vers HTTP : il ne fonctionne qu'en HTTP. Pas dès la deuxième fois,
                // qui peut n'être qu'un double clic sur un lien.
                let give_up = tries > MAX_UPGRADES;
                if let Some(slot) = slot {
                    *slot = (!give_up).then(|| (http.clone(), tries));
                }
                if give_up {
                    let host = adblock::host_of(&http);
                    self.store.lock().unwrap().http_ok.insert(host.clone());
                    if let Some(v) = self.view_of(id) { let _ = v.load_url(&http); }
                    if id == self.active || id >= PANEL_BASE {
                        let text = self.tr("{0} ne prend pas en charge une connexion sécurisée (HTTPS).", &[&host]);
                        self.show_info(text, vec![], Some(6));
                    }
                    return false;
                }
                self.store.lock().unwrap().record_upgrade();
                // L'adresse affichée ne change qu'à l'arrivée de la nouvelle page (UserEvent::Load) : sinon
                // la page encore ouverte s'afficherait sous l'adresse d'un autre site.
                if let Some(v) = self.view_of(id) { let _ = v.load_url(&https); }
            }
            UserEvent::NavDone(id, ok, cancelled) => {
                if cancelled {
                    return false;
                }
                let http = self.upgraded_mut(id).and_then(|u| u.take());
                if let (false, Some((http, _))) = (ok, http) {
                    // Le site ne répond pas en HTTPS : on propose de continuer en HTTP.
                    if id == self.active || id >= PANEL_BASE {
                        let host = adblock::host_of(&http);
                        let text = self.tr("{0} ne prend pas en charge une connexion sécurisée (HTTPS).", &[&host]);
                        let buttons = vec![(self.tr("Continuer en HTTP", &[]), format!("httpcontinue:{id}|{http}"), false)];
                        self.show_info(text, buttons, None);
                    }
                }
            }
            UserEvent::AccelProbe(id, req) => {
                #[cfg(windows)]
                win::accel_decide(id, req, self.store.clone(), self.proxy.clone());
                #[cfg(target_os = "linux")]
                linux::accel_decide(id, req, self.store.clone(), self.proxy.clone());
                #[cfg(target_os = "macos")]
                let _ = (id, req);
            }
            UserEvent::Video(tab, msg) => self.video_event(tab, msg),
            UserEvent::RiskyDownload(_tab, rid, file, host) => {
                let host = shown_host(&host);
                let text = if threats::tricky_name(&file) {
                    let shown: String = file.chars().filter(|c| !matches!(c, '\u{200e}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
                    self.tr("Attention, sûrement un virus : {0} (envoyé par {1}) est un programme qui se fait passer pour un document. Supprime-le.", &[&shown, &host])
                } else {
                    self.tr("{0} est un programme qui peut modifier ton PC (envoyé par {1}). Le garder seulement si tu fais confiance à ce site.", &[&file, &host])
                };
                let buttons = vec![
                    (self.tr("Supprimer", &[]), format!("dldrop:{rid}"), true),
                    (self.tr("Garder", &[]), format!("dlkeep:{rid}"), false),
                ];
                self.show_info(text, buttons, None);
                #[cfg(windows)]
                win::risky_shown(rid);
                #[cfg(target_os = "linux")]
                linux::risky_shown(rid);
                #[cfg(target_os = "macos")]
                let _ = rid;
            }
            UserEvent::Permission(id, req, origin, kind) => {
                // Onglet caché : refusé sans rien afficher. Avant, Lynxi basculait sur cet onglet, ce qui
                // laissait n'importe quel site en arrière-plan s'afficher par-dessus la page en cours.
                if self.background_tabs.lock().map(|b| b.contains(&id)).unwrap_or(false) {
                    #[cfg(windows)]
                    win::answer_permission(req, false);
                    #[cfg(target_os = "linux")]
                    linux::answer_permission(req, false);
                    return false;
                }
                let what = match kind.as_str() {
                    "camera" => "ta caméra",
                    "microphone" => "ton micro",
                    "geolocation" => "ta position",
                    "notifications" => "t'envoyer des notifications",
                    "clipboard" => "lire ton presse-papiers",
                    "midi" => "tes appareils MIDI",
                    "downloads" => "télécharger plusieurs fichiers",
                    "files" => "modifier des fichiers",
                    "fonts" => "tes polices installées",
                    "windows" => "gérer les fenêtres",
                    _ => "une autorisation",
                };
                let host = shown_host(origin.split("://").nth(1).unwrap_or(&origin));
                let what = self.tr(what, &[]);
                let text = self.tr("{0} demande l'accès à {1}.", &[&host, &what]);
                let buttons = vec![
                    (self.tr("Autoriser", &[]), format!("permallow:{req}"), true),
                    (self.tr("Bloquer", &[]), format!("permdeny:{req}"), false),
                ];
                // Une demande précédente sans réponse est refusée (sinon le site attendrait pour toujours).
                self.answer_perm(None);
                let private = self.tab(id).map(|t| t.private).unwrap_or(true);
                self.show_info(text, buttons, None);
                self.pending_perm = Some(PendingPerm { tab: id, req, origin, kind, private });
            }
            UserEvent::Synced(first, res) => {
                self.syncing = false;
                let text = match &res {
                    Ok((b, p)) => format!("ok:{b}:{p}"),
                    Err(e) => format!("error:{}", errors::friendly(&self.lang, e)),
                };
                if first && res.is_err() {
                    // Mauvaise phrase secrète ou dossier inaccessible : la synchronisation n'est pas activée.
                    let mut st = self.store.lock().unwrap();
                    st.settings.sync_dir.clear();
                    st.save_settings();
                    sync::forget_pass(&data_dir().join("profil"));
                }
                self.store.lock().unwrap().sync_status = text;
                self.bar_sent.set(0);
                self.sync();
                self.refresh_pages("settings");
                // Onglets envoyés depuis un autre PC.
                let inbox = std::mem::take(&mut self.store.lock().unwrap().inbox);
                if !inbox.is_empty() {
                    let n = inbox.len().to_string();
                    for (url, _) in inbox {
                        self.add_tab(url, String::new(), false, None);
                    }
                    self.save_session();
                    self.sync();
                    let text = self.tr("{0} onglet(s) reçu(s) de ton autre PC.", &[&n]);
                    self.show_info(text, vec![], Some(6));
                }
            }
            UserEvent::ExtInstalled(id, res) => {
                match res {
                    Ok(path) => {
                        self.store.lock().unwrap().ext_status = format!("loading:{id}");
                        #[cfg(windows)]
                        win::add_extension(&self.toolbar, &path, self.proxy.clone());
                        #[cfg(not(windows))]
                        let _ = path;
                    }
                    Err(e) => self.store.lock().unwrap().ext_status = format!("error:{}", errors::friendly(&self.lang, &e)),
                }
                self.refresh_pages("extensions");
            }
            UserEvent::ExtAdded(res) => {
                self.store.lock().unwrap().ext_status = match res {
                    Ok(name) => format!("done:{name}"),
                    Err(e) => format!("error:{}", errors::friendly(&self.lang, &e)),
                };
                #[cfg(windows)]
                win::list_extensions(&self.toolbar, self.proxy.clone());
                self.refresh_pages("extensions");
            }
            UserEvent::ExtChanged => {
                #[cfg(windows)]
                win::list_extensions(&self.toolbar, self.proxy.clone());
            }
            UserEvent::ExtList(list) => {
                // Extensions présentes sur le disque mais pas dans le profil (profil effacé) : on les recharge. Une seule
                // fois : une extension que le moteur refuse serait sinon redemandée sans fin.
                #[cfg(windows)]
                for e in extensions::installed(&extensions_dir(), &self.lang) {
                    if !list.iter().any(|(id, _, _)| *id == e.id) && self.ext_retried.insert(e.id.clone()) {
                        win::add_extension(&self.toolbar, &extensions_dir().join(&e.id), self.proxy.clone());
                    }
                }
                self.store.lock().unwrap().ext_loaded = list;
                self.refresh_pages("extensions");
                self.sync();
            }
            UserEvent::Tasks(procs) => {
                if std::mem::take(&mut self.ram_check) {
                    self.limit_memory(&procs);
                }
                let v = self.tasks_json(procs);
                // Carte de survol ouverte : on y ajoute la mémoire de l'onglet.
                if let (Some(h), Some(tab)) = (&self.hover, self.hover_tab) {
                    let mem = v["tabs"].as_array().and_then(|rows| rows.iter().find(|r| r["tab"] == tab)).and_then(|r| r["mem"].as_u64()).unwrap_or(0);
                    if mem > 0 {
                        let mb = format!("{} {}", (mem as f64 / 1_048_576.0).round(), self.tr("Mo", &[]));
                        let text = self.tr("Mémoire utilisée : {0}", &[&mb]);
                        let _ = h.evaluate_script(&format!("setMem({})", json!(text)));
                    }
                }
                self.store.lock().unwrap().tasks = v;
            }
            UserEvent::Pdf(id, url) => {
                let viewer = pdfviewer::viewer_url(&url);
                if id >= PANEL_BASE {
                    if let Some(v) = self.panel_views.get(&(id - PANEL_BASE)) { let _ = v.load_url(&viewer); }
                } else if let Some(t) = self.tab_mut(id) {
                    if let Some(v) = &t.view { let _ = v.load_url(&viewer); }
                }
            }
            UserEvent::Tor(progress, err) => {
                let stopped = err == "stopped";
                if let Some(t) = &mut self.tor {
                    if !stopped && err.is_empty() {
                        t.progress = progress;
                    }
                }
                if stopped {
                    self.tor = None;
                }
                let status = self.tor_status(if stopped { "stopped" } else { &err });
                self.store.lock().unwrap().tor_status = status;
                self.refresh_country_pages();
            }
            UserEvent::Thumb(id, data) => {
                if let Some(t) = self.tab_mut(id) {
                    t.thumb = data;
                }
            }
            UserEvent::Audio(id, on) => {
                if let Some(t) = self.tab_mut(id) { t.audible = on; }
                self.sync();
            }
            UserEvent::Danger(id, url) => {
                self.store.lock().unwrap().record_threat();
                let page = format!("{}?u={}", internal_url("danger"), pages::percent_encode(&url));
                if id >= PANEL_BASE {
                    if let Some(v) = self.panel_views.get(&(id - PANEL_BASE)) { let _ = v.load_url(&page); }
                    return false;
                }
                if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) { let _ = v.load_url(&page); }
            }
            UserEvent::ClipboardTrap(text) => {
                self.trapped = Some(text);
                let text = self.tr("Commande piégée retirée du presse-papiers. Si un site te demande de coller quelque chose dans « Exécuter » ou un terminal, c'est un virus : ferme-le.", &[]);
                let buttons = vec![
                    (self.tr("J'ai compris", &[]), "infoclose".to_string(), true),
                    (self.tr("La remettre (je sais ce que c'est)", &[]), "cliprestore".to_string(), false),
                ];
                self.show_info(text, buttons, None);
            }
            UserEvent::PopupClosed(id, real) => {
                let view = if id >= PANEL_BASE { self.panel_views.get(&(id - PANEL_BASE)) } else { self.tab(id).and_then(|t| t.view.as_ref()) };
                if let Some(v) = view {
                    #[cfg(windows)]
                    win::watch_tab_again(v);
                    // Le clavier revient à la page : sinon, même Ctrl+L ne ferait rien avant un clic.
                    if real && (id >= PANEL_BASE || id == self.active) {
                        let _ = v.focus();
                    }
                }
            }
            UserEvent::EngineGone(n) => return self.revive_engine(n),
            UserEvent::TabEngineGone(id) => {
                let Some(t) = self.tab_mut(id) else { return false };
                t.view = None;
                t.suspended = false;
                t.loading = false;
                if id == self.active && self.page_fullscreen {
                    self.page_fullscreen = false;
                    self.set_fullscreen(self.fullscreen);
                }
                // Plus de 5 arrêts en 20 secondes : la page n'est plus rouverte toute seule (un clic sur l'onglet le fait).
                self.tab_stops.retain(|t| t.elapsed() < Duration::from_secs(20));
                self.tab_stops.push(Instant::now());
                if self.tab_stops.len() <= 5 {
                    self.select(self.active);
                } else {
                    self.sync();
                }
            }
            UserEvent::AppLink(url) => {
                let scheme = url.split(':').next().unwrap_or("").chars().take(40).collect::<String>();
                let text = self.tr("Un site a voulu ouvrir un outil de Windows souvent utilisé par les virus ({0}) : Lynxi l'a bloqué.", &[&scheme]);
                self.show_info(text, vec![], Some(12));
            }
            UserEvent::Clean(id, url) => {
                self.store.lock().unwrap().record_clean();
                if id >= PANEL_BASE {
                    if let Some(v) = self.panel_views.get(&(id - PANEL_BASE)) { let _ = v.load_url(&url); }
                    return false;
                }
                if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) { let _ = v.load_url(&url); }
            }
            UserEvent::Cosmetic(id, body) => {
                let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) else { return false };
                let Ok(req) = serde_json::from_str::<serde_json::Value>(&body) else { return false };
                let url = req["u"].as_str().unwrap_or("");
                // L'adresse annoncée par la page doit être celle de l'onglet (même site).
                let tab_url = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
                let host = adblock::host_of(url);
                if host.is_empty() || !adblock::same_site(&host, &adblock::host_of(&tab_url)) || !self.store.lock().unwrap().adblock_on(&host) {
                    return false;
                }
                let list = |k: &str| -> Vec<String> {
                    req[k].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).filter(|s| s.len() < 200).take(2000).map(String::from).collect()).unwrap_or_default()
                };
                let sel = filters::cosmetic(url, &list("c"), &list("i"), req["f"].as_bool() == Some(true));
                if !sel.is_empty() {
                    let _ = view.evaluate_script(&format!("window.__lxCos && window.__lxCos({})", script_json(&serde_json::to_string(&filters::css(&sel)).unwrap_or_default())));
                }
            }
            UserEvent::Picked(id, sel) => {
                // Accepté seulement si l'utilisateur a lancé « Masquer cet élément » dans cet onglet.
                if self.picking.take() != Some(id) {
                    return false;
                }
                let url = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
                let Some(rule) = filters::hide_rule(&adblock::host_of(&url), &sel) else { return false };
                {
                    let mut st = self.store.lock().unwrap();
                    if !st.settings.user_filters.lines().any(|l| l.trim() == rule) {
                        if !st.settings.user_filters.is_empty() && !st.settings.user_filters.ends_with('\n') {
                            st.settings.user_filters.push('\n');
                        }
                        st.settings.user_filters.push_str(&rule);
                        st.settings.user_filters.push('\n');
                        st.save_settings();
                    }
                }
                self.start_filters(false);
                let text = self.tr("Élément masqué. Tu peux retirer la règle dans Paramètres → Bloqueur → Mes filtres.", &[]);
                self.show_info(text, vec![], Some(6));
            }
            UserEvent::Media(id, info) => {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&info) else { return false };
                let clip = |k: &str, n: usize| v[k].as_str().unwrap_or("").chars().take(n).collect::<String>();
                let img = clip("img", 2000);
                // Pochette chargée par l'interface, avec les cookies du profil principal : pas pour un conteneur.
                let ok = self.tab(id).is_some_and(|t| Self::main_profile(t) && image_ok(&t.url, &img)) && img.starts_with("https://");
                let img = if ok || img.starts_with("data:image/") { img } else { String::new() };
                let media = json!({ "t": clip("t", 200), "a": clip("a", 200), "img": img, "p": v["p"].as_bool() == Some(true),
                                    "n": v["n"].as_bool() == Some(true), "b": v["b"].as_bool() == Some(true) });
                if let Some(t) = self.tab_mut(id) {
                    t.media = Some(media);
                }
                self.sync();
            }
            UserEvent::Filters => {}
            #[cfg(not(windows))]
            UserEvent::Rules(lists) => native::load_rules(lists, &base_dir().join("webkit-rules"), self.proxy.clone()),
            #[cfg(not(windows))]
            UserEvent::RulesReady => self.for_all_windows(|a| {
                let views = a.tabs.iter().filter_map(|t| t.view.as_ref().map(|v| (v, t.url.as_str())));
                for (v, url) in views {
                    native::apply_rules(v, a.store.lock().unwrap().adblock_on(&adblock::host_of(url)));
                }
                for v in a.panel_views.values() {
                    native::apply_rules(v, a.store.lock().unwrap().settings.adblock);
                }
            }),
            #[cfg(not(windows))]
            UserEvent::PageCrashed(id) => {
                // Une fois par demi-minute au plus : une page qui plante à chaque chargement ne doit pas tourner en boucle.
                let now = Instant::now();
                self.crashes.retain(|c| now.duration_since(c.1) < Duration::from_secs(30));
                if !self.crashes.iter().any(|c| c.0 == id) {
                    self.crashes.push((id, now));
                    if let Some(v) = self.view_of(id) { let _ = v.reload(); }
                }
            }
            #[cfg(target_os = "macos")]
            UserEvent::Quit => {
                self.quit_all = true;
                return true;
            }
        }
        false
    }

    /// Commandes de la barre d'outils et des raccourcis. Renvoie true pour quitter.
    fn command(&mut self, cmd: &str) -> bool {
        if std::env::var_os("LYNXI_DEBUG").is_some() { eprintln!("cmd: {cmd}"); }
        let (name, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        let active = self.active;
        if let Some(quit) = self.tab_command(name, arg) {
            return quit;
        }
        if self.panel_command(name, arg) {
            return false;
        }
        match name {
            "containertab" if arg.is_empty() || arg.contains(',') => self.container_menu("containeropen", None, arg),
            "containeropen" => {
                if let Ok(c) = arg.parse::<u32>() {
                    let id = self.add_tab(internal_url("newtab"), String::new(), false, None);
                    if let Some(t) = self.tab_mut(id) {
                        t.container = Some(c).filter(|c| *c > 0);
                    }
                    self.select(id);
                    self.save_session();
                }
            }
            // « Rouvrir dans un conteneur » (menu de l'onglet) : liste, puis réouverture.
            "reopenin" => {
                let mut it = arg.split(',');
                let tab: u32 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let rest: Vec<&str> = it.collect();
                if rest.len() == 1 {
                    let c: u32 = rest[0].parse().unwrap_or(0);
                    // Jamais une page privée : elle se rouvrirait dans un onglet qui garde tout.
                    if let Some(t) = self.tab(tab).filter(|t| !t.private) {
                        let url = t.url.clone();
                        let id = self.add_tab(url, String::new(), false, Some(tab));
                        if let Some(n) = self.tab_mut(id) {
                            n.container = Some(c).filter(|c| *c > 0);
                        }
                        self.select(id);
                        self.close_tab(tab);
                        self.save_session();
                    }
                } else {
                    self.container_menu("reopenin", Some(tab), &rest.join(","));
                }
            }
            "countrytab" if arg.is_empty() || arg.contains(',') => self.country_menu("countrytab", arg),
            "countrytab" => self.open_country_tab(arg),
            "countrypick" => self.country_menu("setcountry", arg),
            "setcountry" => {
                if tor::country(arg).is_some() {
                    self.ensure_tor(arg);
                }
            }
            "hover" => self.show_hover(arg),
            "hoverretry" => {
                // Toujours sur le même onglet ? On affiche la carte, maintenant prête.
                let id = arg.split(',').next().and_then(|v| v.parse::<u32>().ok());
                if id.is_some() && id == self.hover_tab {
                    self.show_hover(arg);
                }
            }
            "hoverend" => self.hide_hover(),
            "hoversize" => {
                if let (Some(h), Ok(hh)) = (&self.hover, arg.parse::<f64>()) {
                    let _ = h.set_bounds(rect(self.hover_pos.0, self.hover_pos.1, 280.0, hh));
                }
            }
            "focused" => {
                // Clic dans la barre d'outils : la fenêtre d'une extension se ferme.
                if self.popup.as_ref().map(|p| p.kind == "extpopup").unwrap_or(false) {
                    self.close_popup();
                }
            }
            "show" => {
                if !self.host.window.is_visible() {
                    self.host.window.set_visible(true);
                }
            }
            "exts" => self.ext_menu(arg),
            "profmenu" => self.profile_menu(arg),
            "profiles" => self.open_internal("profiles"),
            "profileopen" => {
                if let Err(e) = profiles::open(arg) {
                    let text = self.tr("Impossible d'ouvrir ce profil : {0}", &[&e]);
                    self.show_info(text, vec![], Some(6));
                }
            }
            "extpopup" => self.ext_popup(arg),
            "extensions" => self.open_internal("extensions"),
            "tasks" => self.open_internal("tasks"),
            "ready" => {
                // La fenêtre n'apparaît qu'une fois la barre d'outils prête (pas de flash blanc).
                if !self.host.window.is_visible() {
                    self.host.window.set_visible(true);
                }
                self.ensure_sidebar();
                self.ensure_strip();
                self.layout();
                // La barre vient de (re)charger : on lui renvoie les favoris.
                self.bar_sent.set(0);
                self.sync();
            }
            "new" => self.open_tab(None, false, None),
            "newprivate" => self.open_tab(None, true, None),
            "newwindow" => self.win_reqs.push(WinReq::Urls(Vec::new(), false)),
            "fsnoteend" => {
                if self.fs_note.as_ref().is_some_and(|n| n.0.to_string() == arg) {
                    self.fs_note = None;
                }
            }
            "crashask" => {
                if self.crash_report.is_some() {
                    let text = self.tr("Lynxi s'est fermé à cause d'une erreur la dernière fois. Tu peux signaler le problème pour qu'il soit corrigé.", &[]);
                    let buttons = vec![
                        (self.tr("Signaler le problème", &[]), "crashsend".to_string(), true),
                        (self.tr("Ignorer", &[]), "infoclose".to_string(), false),
                    ];
                    self.show_info(text, buttons, None);
                }
            }
            "engineask" => {
                if let Some(v) = old_engine() {
                    let text = self.tr("Le moteur web de Windows (WebView2 {0}) est trop ancien : il a des failles déjà utilisées par des pirates.", &[&v]);
                    let buttons = vec![
                        (self.tr("Mettre à jour", &[]), "engineget".to_string(), true),
                        (self.tr("Plus tard", &[]), "infoclose".to_string(), false),
                    ];
                    self.show_info(text, buttons, None);
                }
            }
            "engineget" => {
                self.close_info();
                self.open_tab(Some("https://developer.microsoft.com/microsoft-edge/webview2/#download-section".into()), false, Some(self.active));
            }
            "crashsend" => {
                // On montre d'abord le rapport (rien n'est envoyé sans que l'utilisateur le voie).
                self.close_info();
                self.crash_report = None;
                self.open_tab(Some(format!("{}#report", internal_url("settings"))), false, None);
            }
            "updatenow" => {
                if let Some(u) = self.pending_update.clone() {
                    let text = self.tr("Téléchargement de la mise à jour…", &[]);
                    self.show_info(text, vec![], None);
                    update::download(u, self.proxy.clone());
                }
            }
            "updatenotes" => {
                if let Some(page) = self.pending_update.as_ref().map(|u| u.page.clone()).filter(|p| p.starts_with("https://")) {
                    self.open_tab(Some(page), false, None);
                }
            }
            // Proposition « navigateur par défaut » (barre d'information au démarrage).
            "defaultask" => {
                let ask = self.store.lock().unwrap().settings.default_prompt;
                if ask && is_default_browser() == Some(false) {
                    let text = self.tr("Lynxi n'est pas ton navigateur par défaut", &[]);
                    let buttons = vec![
                        (self.tr("Définir par défaut", &[]), "setdefault".to_string(), true),
                        (self.tr("Ne plus demander", &[]), "nodefaultask".to_string(), false),
                    ];
                    self.show_info(text, buttons, Some(30));
                }
            }
            "setdefault" => {
                self.close_info();
                #[cfg(windows)]
                win::open_default_apps();
                #[cfg(not(windows))]
                native::set_default_browser();
            }
            "nodefaultask" => {
                self.close_info();
                let mut st = self.store.lock().unwrap();
                st.settings.default_prompt = false;
                st.save_settings();
            }
            "newprivatewindow" => self.win_reqs.push(WinReq::Urls(Vec::new(), true)),
            // Onglet lâché hors de la barre : sur la barre d'onglets d'une autre fenêtre, il y est
            // rattaché ; ailleurs, il part dans une nouvelle fenêtre.
            "dropout" => {
                if let Ok(id) = arg.parse::<u32>() {
                    match self.drop_target(false) {
                        Some(dest) => return self.merge_into(id, dest),
                        None => {
                            self.set_drop_hint(None);
                            if self.tabs.len() > 1 {
                                self.win_reqs.push(WinReq::Move(id));
                            }
                        }
                    }
                }
            }
            // Menu de l'onglet : « Déplacer vers la fenêtre … ».
            "towindow" => {
                let mut it = arg.split(',').map(|x| x.parse::<u32>());
                if let (Some(Ok(id)), Some(Ok(dest))) = (it.next(), it.next()) {
                    if dest != self.key {
                        return self.merge_into(id, dest);
                    }
                }
            }
            // Onglet tiré hors de la barre (1) ou revenu dessus (0) : surbrillance de la fenêtre visée.
            "draghover" => {
                let target = if arg == "1" { self.drop_target(false) } else { None };
                self.set_drop_hint(target);
            }
            // Onglet d'une fenêtre qui n'a que lui : le tirer déplace la fenêtre ; lâchée sur la barre
            // d'onglets d'une autre fenêtre, l'onglet y retourne (Windows prévient à la fin du déplacement).
            "dragtab" => {
                if let Ok(id) = arg.parse::<u32>() {
                    self.merge_drag = (cfg!(windows) && !self.others.is_empty() && self.tabs.len() == 1 && self.index_of(id).is_some())
                        .then(|| (self.key, id, Instant::now()));
                }
                let _ = self.host.window.drag_window();
            }
            // Onglet glissé hors de la barre, ou « Déplacer vers une nouvelle fenêtre ».
            "movewindow" => {
                if let Ok(id) = arg.parse::<u32>() {
                    if self.tabs.len() > 1 {
                        self.win_reqs.push(WinReq::Move(id));
                    }
                }
            }
            "close" => {
                let id = arg.parse().unwrap_or(active);
                return self.close_tab(id);
            }
            "select" => {
                if let Ok(id) = arg.parse() {
                    self.select(id);
                }
            }
            "nexttab" | "prevtab" => {
                if let Some(i) = self.index_of(active) {
                    let n = self.tabs.len();
                    let j = if name == "nexttab" { (i + 1) % n } else { (i + n - 1) % n };
                    self.select(self.tabs[j].id);
                }
            }
            _ if name.starts_with("tab") && name.len() == 4 => {
                // « tab1 » … « tab8 » : n-ième onglet ; « tab9 » : le dernier (« tab0 » ne fait plus planter).
                let n: usize = name[3..].parse().unwrap_or(1).max(1);
                let Some(last) = self.tabs.len().checked_sub(1) else { return false };
                let i = if n == 9 { last } else { (n - 1).min(last) };
                self.select(self.tabs[i].id);
            }
            "move" => {
                // déplacement d'un onglet par glisser-déposer : "move:ID,POSITION"
                if let Some((id, pos)) = arg.split_once(',') {
                    if let (Ok(id), Ok(pos)) = (id.parse::<u32>(), pos.parse::<usize>()) {
                        if let Some(i) = self.index_of(id) {
                            let mut t = self.tabs.remove(i);
                            let pos = pos.min(self.tabs.len());
                            // Le groupe suit les voisins : entre deux onglets d'un même groupe, on y entre.
                            let left = pos.checked_sub(1).and_then(|p| self.tabs.get(p)).map(|x| (x.group, x.pinned));
                            let right = self.tabs.get(pos).map(|x| (x.group, x.pinned));
                            if !t.pinned {
                                t.group = match (left, right) {
                                    (Some((lg, _)), Some((rg, _))) if lg == rg => lg,
                                    (Some((lg, _)), _) if lg == t.group => lg,
                                    (_, Some((rg, _))) if rg == t.group => rg,
                                    _ => None,
                                };
                            }
                            self.tabs.insert(pos, t);
                            self.normalize_tabs();
                            self.sync();
                            self.save_session();
                        }
                    }
                }
            }
            "back" => {
                let Some(t) = self.current() else { return false };
                adblock::expect_navigation(t.id);
                // Début de l'historique de cette vue : la page d'avant était dans l'autre (voir go).
                #[cfg(windows)]
                if t.view.as_ref().is_some_and(|v| !win::can_go_back(v)) {
                    if let Some(url) = self.tab_mut(active).and_then(|t| t.before.take()) {
                        self.go(active, &url);
                        if let Some(t) = self.tab_mut(active) { t.before = None; }
                    }
                    return false;
                }
                if let Some(v) = &t.view { let _ = v.evaluate_script("history.back()"); }
            }
            "forward" => { if let Some(t) = self.current() { adblock::expect_navigation(t.id); if let Some(v) = &t.view { let _ = v.evaluate_script("history.forward()"); } } }
            "reload" => { if let Some(t) = self.current() { adblock::expect_navigation(t.id); if let Some(v) = &t.view { let _ = v.reload(); } } }
            "stop" => { if let Some(t) = self.current() { if let Some(v) = &t.view { let _ = v.evaluate_script("window.stop()"); } } }
            "home" => self.go(active, &internal_url("newtab")),
            "go" => self.navigate(arg),
            "focusurl" => {
                let _ = self.toolbar.focus();
                let _ = self.toolbar.evaluate_script("focusUrl()");
            }
            "engine" => {
                if ENGINES.iter().any(|e| e.id == arg) {
                    let mut st = self.store.lock().unwrap();
                    st.settings.engine = arg.to_string();
                    st.save_settings();
                }
                for t in &self.tabs {
                    if internal_page(&t.url) == Some("newtab") {
                        if let Some(v) = &t.view { let _ = v.reload(); }
                    }
                }
                self.sync();
            }
            "star" => {
                if let Some(t) = self.current() {
                    if t.url.starts_with("http") && internal_page(&t.url).is_none() {
                        let (url, title) = (t.url.clone(), t.title.clone());
                        let icon = t.icon.clone();
                        self.store.lock().unwrap().toggle_bookmark(&url, &title, &icon);
                        self.sync();
                    }
                }
            }
            "readlater" => {
                if let Some(t) = self.current() {
                    if t.url.starts_with("http") && internal_page(&t.url).is_none() && !t.private {
                        let (url, title, icon) = (t.url.clone(), t.title.clone(), t.icon.clone());
                        let added = self.store.lock().unwrap().toggle_reading(&url, &title, &icon);
                        let text = self.tr(if added { "Ajouté à la liste de lecture." } else { "Retiré de la liste de lecture." }, &[]);
                        let buttons = vec![(self.tr("Voir la liste", &[]), "readinglist".to_string(), false)];
                        self.show_info(text, buttons, Some(4));
                        if let Some(v) = self.panel_views.get(&0) { let _ = v.evaluate_script("window.refresh && refresh()"); }
                        self.sync();
                    }
                }
            }
            "readinglist" => {
                self.close_info();
                // Dans le panneau latéral s'il est affiché, sinon dans un onglet.
                if self.store.lock().unwrap().settings.panel_bar {
                    if self.panel_open != Some(0) { self.toggle_panel(0); }
                } else {
                    self.open_internal("reading");
                }
            }
            "history" | "bookmarks" | "downloads" | "passwords" => self.open_internal(name),
            "zoomin" => self.set_zoom("in"),
            "zoomout" => self.set_zoom("out"),
            "zoomreset" => self.set_zoom("reset"),
            "fullscreen" => self.set_fullscreen(!self.fullscreen),
            "escape" => {
                if self.find_open {
                    self.set_find(false);
                } else if self.fullscreen {
                    self.set_fullscreen(false);
                }
            }
            "menu" => self.open_menu(),
            "suggest" => self.update_suggest(arg),
            "suggestmove" => self.move_suggest(arg.parse().unwrap_or(1)),
            "suggestclose" => self.close_suggest(),
            "pick" => {
                if let Some(t) = arg.parse::<usize>().ok().and_then(|i| self.suggestions.get(i)).map(|s| s.target.clone()) {
                    self.open_target(&t);
                }
            }
            "enter" => {
                match self.suggest_sel.and_then(|i| self.suggestions.get(i)).map(|s| s.target.clone()) {
                    Some(t) => self.open_target(&t),
                    None => self.navigate(arg),
                }
            }
            "barpos" => {
                if let Some((x, w)) = arg.split_once(',') {
                    if let (Ok(x), Ok(w)) = (x.parse(), w.parse()) {
                        self.bar = (x, w);
                    }
                }
            }
            "reopen" => self.reopen_tab(),
            "open" => {
                if arg.starts_with("http") {
                    self.open_target(arg);
                }
            }
            "opentab" => {
                if arg.starts_with("http") {
                    self.open_tab(Some(arg.to_string()), false, Some(self.active));
                }
            }
            "togglebar" => {
                {
                    let mut st = self.store.lock().unwrap();
                    st.settings.bookmarks_bar = !st.settings.bookmarks_bar;
                    st.save_settings();
                }
                self.bar_sent.set(0);
                self.layout();
                self.sync();
            }
            "reader" => self.toggle_reader(),
            "screenshot" | "screenshotfull" => {
                #[cfg(windows)]
                if let Some(Some(v)) = self.current().map(|t| t.view.as_ref()) {
                    win::screenshot(v, name == "screenshotfull", self.proxy.clone());
                }
                #[cfg(target_os = "linux")]
                if let Some(Some(v)) = self.current().map(|t| t.view.as_ref()) {
                    linux::screenshot(v, name == "screenshotfull", self.proxy.clone());
                }
                #[cfg(target_os = "macos")]
                if let Some(Some(v)) = self.current().map(|t| t.view.as_ref()) {
                    mac::screenshot(v, self.proxy.clone());
                }
            }
            "openfile" => open_path(arg, false),
            "showfile" => open_path(arg, true),
            "infoclose" => {
                self.pending_pw = None;
                self.close_info();
            }
            "cliprestore" => {
                #[cfg(windows)]
                if let Some(t) = self.trapped.take() {
                    win::restore_clipboard(&t);
                }
                self.trapped = None;
                self.close_info();
            }
            "dlkeep" | "dldrop" => {
                #[cfg(windows)]
                if let Ok(rid) = arg.parse::<u64>() {
                    win::answer_risky(rid, name == "dlkeep");
                }
                #[cfg(target_os = "linux")]
                if let Ok(rid) = arg.parse::<u64>() {
                    linux::answer_risky(rid, name == "dlkeep");
                }
                self.close_info();
            }
            "permallow" | "permdeny" => {
                if self.pending_perm.as_ref().map(|p| p.req.to_string()) == Some(arg.to_string()) {
                    self.answer_perm(Some(name == "permallow"));
                }
                self.close_info();
            }
            "httpcontinue" => {
                if let Some((id, http)) = arg.split_once('|').and_then(|(i, u)| Some((i.parse::<u32>().ok()?, u.to_string()))) {
                    if http.starts_with("http://") {
                        self.store.lock().unwrap().http_ok.insert(adblock::host_of(&http));
                        if let Some(v) = self.view_of(id) { let _ = v.load_url(&http); }
                    }
                }
                self.close_info();
            }
            "privacy" => self.open_internal("privacy"),
            "translate" => {
                let url = self.current().map(|t| t.url.clone()).unwrap_or_default();
                if url.starts_with("http") && internal_page(&url).is_none() {
                    let text = self.tr("Traduire cette page avec Google Traduction ? Son adresse sera envoyée à Google.", &[]);
                    let buttons = vec![(self.tr("Traduire", &[]), format!("translatego:{}", self.active), true)];
                    self.show_info(text, buttons, Some(20));
                }
            }
            "profilechanged" => {
                self.profile_state = App::read_profile_state();
                self.update_title();
                self.sync();
            }
            "torcountry" => {
                if tor::country(arg).is_some() {
                    self.ensure_tor(arg);
                }
            }
            "readingopen" => {
                // Ouvre un article de la liste dans un nouvel onglet et le marque comme lu.
                let url = arg.to_string();
                if url.starts_with("http") {
                    self.store.lock().unwrap().set_read(&url, true);
                    self.open_tab(Some(url), false, Some(self.active));
                }
            }
            "translatego" => {
                self.close_info();
                if let Some(t) = arg.parse::<u32>().ok().and_then(|id| self.tab(id)) {
                    let lang = if self.lang == "zh" { "zh-CN".to_string() } else { self.lang.clone() };
                    let enc: String = t.url.bytes().map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
                        _ => format!("%{b:02X}"),
                    }).collect();
                    let target = format!("https://translate.google.com/translate?sl=auto&tl={lang}&u={enc}");
                    if let Some(v) = &t.view { let _ = v.load_url(&target); }
                }
            }
            "pwsave" => {
                if let Some((o, u, p)) = self.pending_pw.take() {
                    self.vault.lock().unwrap().upsert(&o, &u, &p);
                }
                self.close_info();
            }
            "pwnever" => {
                if let Some((o, _, _)) = self.pending_pw.take() {
                    let mut st = self.store.lock().unwrap();
                    st.settings.pw_never.push(o);
                    st.save_settings();
                }
                self.close_info();
            }
            "infoexpire" => {
                if self.info.as_ref().map(|i| i.id.to_string()) == Some(arg.to_string()) {
                    self.close_info();
                }
            }
            "adblocksite" => {
                let url = self.current().map(|t| t.url.clone()).unwrap_or_default();
                if url.starts_with("http") {
                    self.store.lock().unwrap().toggle_adblock_site(&adblock::host_of(&url));
                    if let Some(Some(v)) = self.current().map(|t| t.view.as_ref()) {
                        #[cfg(not(windows))]
                        native::apply_rules(v, self.store.lock().unwrap().adblock_on(&adblock::host_of(&url)));
                        let _ = v.reload();
                    }
                    self.sync();
                }
            }
            "settings" => self.open_internal("settings"),
            "pagetools" => self.page_tools_menu(),
            "savepage" => {
                #[cfg(windows)]
                let ok = self.current().and_then(|t| t.view.as_ref()).map(win::save_page).unwrap_or(false);
                #[cfg(target_os = "linux")]
                let ok = self.current().and_then(|t| t.view.as_ref()).map(linux::save_page).unwrap_or(false);
                #[cfg(target_os = "macos")]
                let ok = self.current().and_then(|t| t.view.as_ref().map(|v| mac::save_page(v, &t.title))).unwrap_or(false);
                if !ok {
                    let text = self.tr("Enregistrer la page n'est pas disponible avec cette version de WebView2. Mets Windows à jour, ou utilise Imprimer → Enregistrer au format PDF.", &[]);
                    self.show_info(text, vec![], Some(8));
                }
            }
            "qrcode" => self.qr_popup(),
            "copied" => {
                let text = self.tr("Lien propre copié.", &[]);
                self.show_info(text, vec![], Some(3));
            }
            "hideelement" => {
                let Some(t) = self.current() else { return false };
                if !t.url.starts_with("http") { return false; }
                let id = t.id;
                if let Some(v) = &t.view {
                    let hint = self.tr("Clique sur l'élément à masquer (Échap pour annuler)", &[]);
                    let _ = v.evaluate_script(&PICKER_JS.replace("__HINT__", &js_str(&hint)));
                    let _ = v.focus();
                }
                self.picking = Some(id);
            }
            "readaloud" => self.run_reader(self.active, "speak"),
            "readersite" => {
                let Some(url) = self.current().map(|t| t.url.clone()) else { return false };
                let host = adblock::host_of(&url);
                if host.is_empty() { return false; }
                let on = {
                    let mut st = self.store.lock().unwrap();
                    let list = &mut st.settings.reader_sites;
                    let on = !list.contains(&host);
                    if on { list.push(host.clone()); } else { list.retain(|h| *h != host); }
                    st.save_settings();
                    on
                };
                if on {
                    self.run_reader(self.active, "auto");
                }
                let text = if on { self.tr("{0} s'ouvrira toujours en mode lecture.", &[&host]) } else { self.tr("{0} ne s'ouvrira plus en mode lecture.", &[&host]) };
                self.show_info(text, vec![], Some(4));
            }
            "panic" => { let _ = self.proxy.send_event(UserEvent::Action("panic:0".into())); }
            "palette" => self.palette(),
            "mediamenu" => self.media_menu(arg),
            "unarchive" | "archivedel" => {
                let a = {
                    let mut st = self.store.lock().unwrap();
                    let i = st.archived.iter().position(|a| a.url == arg);
                    i.and_then(|i| st.unarchive(i))
                };
                if let (Some(a), "unarchive") = (a, name) {
                    let id = self.add_tab(a.url, a.title, false, Some(self.active));
                    self.set_container(id, a.container);
                    self.select(id);
                    self.save_session();
                }
            }
            "print" => { if let Some(t) = self.current() { if let Some(v) = &t.view { let _ = v.print(); } } }
            "devtools" => { if let Some(t) = self.current() { if let Some(v) = &t.view { v.open_devtools(); } } }
            "quit" => {
                self.quit_all = true;
                return true;
            }
            "find" => self.set_find(true),
            "findclose" => self.set_find(false),
            "findtext" => self.find(arg, false, true),
            "findnext" => self.find(arg, false, false),
            "findprev" => self.find(arg, true, false),
            _ => {}
        }
        false
    }

    /// Actions demandées par la page des téléchargements.
    /// « Télécharger la vidéo » (menu ⋮) : qualités proposées pour la vidéo de l'onglet actif.
    fn video_start(&mut self) {
        self.video_of_tab(None, "", false);
    }

    /// Bouton « Télécharger » au survol d'une vidéo : la page de cette vidéo (u), son image d'attente (p)
    /// et s'il y a d'autres vidéos autour (many).
    fn video_post(&mut self, msg: &str) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(msg) else { return };
        let post = v["u"].as_str().filter(|u| !u.is_empty()).map(String::from);
        self.video_of_tab(post, v["p"].as_str().unwrap_or(""), v["many"].as_bool() == Some(true));
    }

    fn video_of_tab(&mut self, post: Option<String>, poster: &str, many: bool) {
        let Some(t) = self.current() else { return };
        // Adresse lue dans la page à l'instant (YouTube change d'adresse sans recharger la page).
        let live = t.view.as_ref().and_then(|v| v.url().ok());
        let (tab, url, tor) = (t.id, live.unwrap_or_else(|| t.url.clone()), t.country.is_some());
        if tor {
            let text = self.tr("Le téléchargement de vidéos n'est pas disponible dans les onglets « autre pays » : il ne passerait pas par Tor.", &[]);
            self.show_info(text, vec![], Some(8));
            return;
        }
        if !video::allowed_url(&url) || internal_page(&url).is_some() {
            let text = self.tr("Ouvre la page d'une vidéo (YouTube, par exemple), puis choisis « Télécharger la vidéo ».", &[]);
            self.show_info(text, vec![], Some(6));
            return;
        }
        // La page annoncée par le bouton doit être sur le site de l'onglet.
        let post = post.filter(|p| video::allowed_url(p) && adblock::same_site(&adblock::host_of(p), &adblock::host_of(&url)));
        let media = video::media_for(tab, poster, many);
        self.video_request(tab, post.unwrap_or(url), media);
    }

    /// Lien de vidéo collé dans la page Téléchargements.
    fn video_from_url(&mut self, url: &str) {
        let url = url.trim().to_string();
        let url = if url.contains("://") { url } else { format!("https://{url}") };
        if !video::allowed_url(&url) || internal_page(&url).is_some() {
            let text = self.tr("Ce n'est pas un lien de page web valide.", &[]);
            self.show_info(text, vec![], Some(6));
            return;
        }
        let Some(tab) = self.current().filter(|t| t.country.is_none()).map(|t| t.id) else { return };
        self.video_request(tab, url, Vec::new());
    }

    /// `media` : flux vus dans l'onglet, essayés si la page n'est pas reconnue.
    fn video_request(&mut self, tab: u32, url: String, media: Vec<video::Media>) {
        let url = video::clean_url(&url);
        if !video::installed() {
            self.video_pending = Some((tab, url, media));
            let mb = video::FIRST_DOWNLOAD_MB.to_string();
            let text = self.tr("Pour télécharger des vidéos, Lynxi utilise yt-dlp, FFmpeg et Deno, des programmes libres. Ils sont téléchargés une seule fois (environ {0} Mo) depuis leurs pages officielles, et vérifiés avant chaque utilisation.", &[&mb]);
            let buttons = vec![
                (self.tr("Installer", &[]), format!("videoinstall:{tab}"), true),
                (self.tr("Plus tard", &[]), "infoclose".to_string(), false),
            ];
            self.show_info(text, buttons, None);
            return;
        }
        self.video_probe(tab, url, media);
    }

    /// Taille lisible : « 350 Mo », « 1,2 Go ».
    fn human_size(&self, b: u64) -> String {
        let mb = b as f64 / 1_048_576.0;
        let (v, unit) = if mb >= 1024.0 { (mb / 1024.0, "Go") } else { (mb, "Mo") };
        let mut n = if v < 10.0 { format!("{v:.1}") } else { format!("{v:.0}") };
        if self.lang == "fr" || self.lang == "de" || self.lang == "es" || self.lang == "it" || self.lang == "pt" || self.lang == "ru" {
            n = n.replace('.', ",");
        }
        format!("{n} {}", self.tr(unit, &[]))
    }

    fn video_probe(&mut self, tab: u32, url: String, media: Vec<video::Media>) {
        let title = self.tab(tab).map(|t| t.title.clone()).unwrap_or_default();
        let text = self.tr("Recherche des qualités disponibles…", &[]);
        self.show_info(text, vec![], None);
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            let msg = match video::probe(&url, &media, &title) {
                Ok(info) => video::Msg::Choices(info),
                Err(e) => video::Msg::Failed(e),
            };
            let _ = p.send_event(UserEvent::Video(tab, msg));
        });
    }

    /// Installe yt-dlp, FFmpeg et Deno (après accord), puis reprend la demande de l'onglet `tab`.
    fn video_install(&mut self, tab: u32) {
        let text = self.tr("Installation des outils vidéo… {0} %", &["0"]);
        self.show_info(text, vec![], None);
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            // Tailles approximatives des trois téléchargements (yt-dlp, FFmpeg, Deno) pour un seul pourcentage.
            const MB: u64 = 1 << 20;
            let (offsets, total) = ([0, 18 * MB, 132 * MB], 176 * MB);
            let last = std::sync::atomic::AtomicU8::new(0);
            let res = video::install(&|step, got, _| {
                let done = offsets[(step.clamp(1, 3) - 1) as usize] + got;
                let pct = (done * 100 / total).min(99) as u8;
                if pct > last.swap(pct, std::sync::atomic::Ordering::Relaxed) {
                    let _ = p.send_event(UserEvent::Video(tab, video::Msg::Installing(pct)));
                }
            });
            let msg = match res {
                Ok(()) => video::Msg::Installed,
                Err(e) => video::Msg::InstallFailed(e),
            };
            let _ = p.send_event(UserEvent::Video(tab, msg));
        });
    }

    fn video_event(&mut self, tab: u32, msg: video::Msg) {
        match msg {
            video::Msg::Installing(pct) => {
                let text = self.tr("Installation des outils vidéo… {0} %", &[&pct.to_string()]);
                self.show_info(text, vec![], None);
            }
            video::Msg::Installed => {
                // On continue avec la vidéo demandée, si son onglet est encore là.
                match self.video_pending.take().filter(|(t, ..)| *t == tab && self.tab(tab).is_some()) {
                    Some((_, url, media)) => self.video_probe(tab, url, media),
                    None => self.close_info(),
                }
            }
            video::Msg::InstallFailed(e) => {
                let text = self.tr("L'installation des outils vidéo a échoué : {0}", &[&errors::friendly(&self.lang, &e)]);
                self.show_info(text, vec![], Some(12));
            }
            video::Msg::Failed(e) => {
                let text = match e.as_str() {
                    "playlist" => self.tr("Cette page est une liste de lecture : ouvre une des vidéos, puis réessaie.", &[]),
                    "drm" => self.tr("Cette vidéo est protégée contre la copie (DRM) : elle ne peut pas être téléchargée.", &[]),
                    "live" => self.tr("Un direct ne peut pas être téléchargé pendant qu'il est en cours.", &[]),
                    "nothing" | "unsupported" => self.tr("Aucune vidéo téléchargeable sur cette page.", &[]),
                    "tools" => self.tr("Les outils vidéo ont été modifiés ou abîmés : choisis à nouveau « Télécharger la vidéo » pour les réinstaller.", &[]),
                    _ => self.tr("Impossible de lire la vidéo : {0}", &[&errors::friendly(&self.lang, &e)]),
                };
                self.show_info(text, vec![], Some(10));
            }
            video::Msg::Choices(info) => {
                self.close_info();
                // L'utilisateur a changé d'onglet entre-temps : on ne propose rien sur un autre onglet.
                if tab != self.active {
                    return;
                }
                let private = self.tab(tab).map(|t| t.private).unwrap_or(true);
                let mut items = vec![json!({ "label": info.title.clone(), "cmd": "popupclose" }), json!({ "sep": true })];
                for (i, c) in info.choices.iter().enumerate() {
                    let label = if c.audio {
                        self.tr("Son seul (MP3)", &[])
                    } else if c.height == 0 {
                        self.tr("Meilleure qualité", &[])
                    } else if c.codec.is_empty() {
                        c.label.clone()
                    } else {
                        format!("{} · {}", c.label, c.codec)
                    };
                    let label = if info.several { format!("{} · {label}", self.tr("Vidéo {0}", &[&c.item.to_string()])) } else { label };
                    let size = if c.size > 0 { format!("~{}", self.human_size(c.size)) } else { String::new() };
                    items.push(json!({ "label": label, "sc": size, "cmd": format!("videopick:{i}") }));
                }
                self.video_pick = Some((tab, info, private));
                let size = self.host.window.inner_size().to_logical::<f64>(self.host.window.scale_factor());
                let (x, y) = (self.menu_x(size.width), TABS_H + NAV_H - 4.0);
                self.open_ctx("video", json!(items), x, y);
            }
        }
    }

    /// Qualité choisie dans la liste : le téléchargement commence (page Téléchargements).
    fn video_choose(&mut self, n: usize) {
        let Some((_tab, info, private)) = self.video_pick.take() else { return };
        let Some(c) = info.choices.get(n).cloned() else { return };
        let dir = video::downloads_dir();
        let id = {
            let mut st = self.store.lock().unwrap();
            let id = st.start_download(info.url.clone(), dir.display().to_string(), c.size as i64, private, false);
            st.set_download_video(id, c.format.clone(), c.audio, video::file_name(&info.title, c.audio), c.item, info.referer.clone());
            id
        };
        let limit = self.store.lock().unwrap().settings.dl_limit_kb as u64 * 1024;
        let connections = self.video_connections(private);
        let choice = Some((c.clone(), info.title.clone(), info.id.clone()));
        let name = if info.referer.is_empty() { String::new() } else { info.title.clone() };
        let req = video::Request { id, url: info.url.clone(), referer: info.referer.clone(), name, item: c.item, dir, format: c.format, audio: c.audio, size: c.size, limit, connections, choice };
        video::start(req, self.video_notify());
        let text = self.tr("Téléchargement de « {0} » commencé.", &[&info.title]);
        let buttons = vec![(self.tr("Téléchargements", &[]), "downloads".to_string(), false)];
        self.show_info(text, buttons, Some(6));
        self.refresh_downloads_pages();
        self.sync();
    }

    /// Connexions par flux pour les vidéos : comme les téléchargements accélérés (réglage, jamais en privé).
    fn video_connections(&self, private: bool) -> usize {
        let st = self.store.lock().unwrap();
        if st.settings.dl_accel && !private { st.settings.dl_connections.clamp(2, 16) as usize } else { 0 }
    }

    /// Reprend (ou relance) un téléchargement de vidéo : yt-dlp repart des morceaux déjà reçus.
    fn resume_video(&self, dl: &store::Download) {
        let limit = self.store.lock().unwrap().settings.dl_limit_kb as u64 * 1024;
        self.store.lock().unwrap().set_download_paused(dl.id, false);
        let req = video::Request {
            id: dl.id,
            url: dl.url.clone(),
            name: if dl.video_referer.is_empty() { String::new() } else { dl.file.rsplit_once('.').map(|f| f.0).unwrap_or(&dl.file).to_string() },
            referer: dl.video_referer.clone(),
            item: dl.video_item,
            dir: std::path::PathBuf::from(&dl.path),
            format: dl.video.clone(),
            audio: dl.video_audio,
            size: dl.total.max(0) as u64,
            limit,
            connections: self.video_connections(dl.private),
            choice: None,
        };
        video::start(req, self.video_notify());
    }

    /// Comme pour les téléchargements accélérés, avec des messages d'erreur traduits.
    fn video_notify(&self) -> accel::Notify {
        let inner = accel_notify(self.store.clone(), self.proxy.clone());
        // Texte français : `accel_notify` le traduit (comme toutes les erreurs de téléchargement).
        let tools = "Les outils vidéo ont été modifiés ou abîmés : choisis à nouveau « Télécharger la vidéo » pour les réinstaller.";
        Arc::new(move |id, u| match u {
            accel::Update::Failed(e) if e == "tools" => inner(id, accel::Update::Failed(tools.to_string())),
            u => inner(id, u),
        })
    }

    /// Reprend un téléchargement accéléré en pause (pendant cette session avec ses cookies,
    /// sinon depuis l'état enregistré à côté du fichier).
    fn resume_accel(&self, dl: &store::Download) {
        let conns = self.store.lock().unwrap().settings.dl_connections.clamp(2, 16) as usize;
        let req = accel::take_paused(dl.id).or_else(|| accel::request_from_disk(dl.id, &dl.path, conns));
        let Some(mut req) = req else {
            let mut st = self.store.lock().unwrap();
            st.set_download_error(dl.id, self.tr("Le fichier en cours a disparu. Clique sur « Recommencer ».", &[]));
            st.finish_download(dl.id, "failed", None);
            return;
        };
        req.connections = conns;
        self.store.lock().unwrap().set_download_paused(dl.id, false);
        accel::start(req, accel::load_resume(&dl.path), accel_notify(self.store.clone(), self.proxy.clone()));
    }

    fn page_action(&mut self, action: &str) {
        let (cmd, arg) = action.split_once(':').unwrap_or((action, "0"));
        let (name, id): (&str, u32) = (cmd, arg.parse().unwrap_or(0));
        match cmd {
            #[cfg(windows)]
            "clearpw" | "clearaf" => {
                // La barre d'outils utilise le même profil que les onglets normaux, et elle est toujours là.
                let (pw, af) = (cmd == "clearpw", cmd == "clearaf");
                win::clear_saved(&self.toolbar, pw, af);
                for v in self.container_views() { win::clear_saved(v, pw, af); }
                return;
            }
            #[cfg(windows)]
            "autofill" => {
                let (pw, af) = {
                    let st = self.store.lock().unwrap();
                    (st.settings.passwords, st.settings.autofill)
                };
                let _ = pw;
                for v in self.all_views() { win::apply_autofill(v, false, af); }
                return;
            }
            "updatecheck" => {
                update::check(self.proxy.clone(), true);
                return;
            }
            "filters" => {
                self.start_filters(id == 1);
                return;
            }
            "crashgithub" => {
                let report = crash::report(&data_dir(), &self.lang);
                self.open_tab(Some(crash::issue_url(&report)), false, None);
                return;
            }
            "cookiesweep" => {
                if id == self.sweep_gen {
                    self.sweep_cookies();
                }
                return;
            }
            "keys" => {
                // Raccourcis modifiés : la barre d'outils et les nouveaux onglets les utilisent.
                self.keys_js = keys_js(&self.store.lock().unwrap().settings);
                let _ = self.toolbar.load_html(&toolbar_html(&self.head(), &ui_keys(&self.keys_js)));
                self.bar_sent.set(0);
                self.sidebar = None;
                self.ensure_sidebar();
                self.layout();
                return;
            }
            "sync" | "syncfirst" => {
                self.start_sync(name == "syncfirst");
                return;
            }
            "extinstall" => {
                let id = arg.to_string();
                self.store.lock().unwrap().ext_status = format!("download:{id}");
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    let _ = std::fs::create_dir_all(extensions_dir());
                    #[cfg(windows)]
                    let res = extensions::install(&id, &extensions_dir());
                    #[cfg(not(windows))]
                    let res = Err("les extensions ne sont disponibles que sous Windows".to_string());
                    let _ = p.send_event(UserEvent::ExtInstalled(id, res));
                });
                return;
            }
            "extenable" | "extremove" => {
                let (id, on) = arg.split_once(',').unwrap_or((arg, "0"));
                #[cfg(windows)]
                win::change_extension(&self.toolbar, id.to_string(), (name == "extenable").then_some(on == "1"), self.proxy.clone());
                if name == "extremove" && id.len() == 32 && id.bytes().all(|c| c.is_ascii_lowercase()) {
                    let _ = std::fs::remove_dir_all(extensions_dir().join(id));
                    #[cfg(not(windows))]
                    self.store.lock().unwrap().ext_loaded.retain(|e| e.0 != id);
                }
                let _ = on;
                return;
            }
            "extopen" => {
                // Page de l'extension (popup ou options) dans un nouvel onglet.
                let (id, which) = arg.split_once(',').unwrap_or((arg, "popup"));
                if let Some(e) = extensions::installed(&extensions_dir(), &self.lang).into_iter().find(|e| e.id == id) {
                    let page = if which == "options" { e.options.or(e.popup) } else { e.popup.or(e.options) };
                    if let Some(p) = page {
                        self.open_tab(Some(format!("chrome-extension://{id}/{p}")), false, Some(self.active));
                    }
                }
                return;
            }
            "tasks" => {
                #[cfg(windows)]
                win::process_infos(&self.toolbar, self.proxy.clone());
                #[cfg(not(windows))]
                {
                    let v = self.tasks_json(Vec::new());
                    self.store.lock().unwrap().tasks = v;
                }
                return;
            }
            "taskclose" | "taskdiscard" => {
                if let Ok(id) = arg.parse::<u32>() {
                    if name == "taskclose" {
                        // Dernier onglet de la fenêtre : un nouvel onglet le remplace (une fenêtre n'est jamais vide).
                        if self.tabs.len() == 1 && self.tab(id).is_some() {
                            self.open_tab(None, false, None);
                        }
                        self.close_tab(id);
                    } else if id != self.active {
                        if let Some(t) = self.tab_mut(id) { t.close_view(); t.suspended = false; }
                    }
                    self.sync();
                }
                return;
            }
            "profile" => {
                // Protection contre le pistage et thème des sites : appliqués tout de suite.
                #[cfg(windows)]
                {
                    let (level, scheme) = {
                        let st = self.store.lock().unwrap();
                        (st.settings.tracking.clone(), st.settings.color_scheme.clone())
                    };
                    for v in self.all_views() { win::apply_profile(v, &level, &scheme); }
                }
                #[cfg(not(windows))]
                {
                    let theme = site_theme(&self.store.lock().unwrap().settings);
                    self.for_all_windows(|a| a.host.window.set_theme(theme));
                }
                return;
            }
            "refresh" => {
                self.privacy_js = privacy_js(&self.store.lock().unwrap().settings);
                self.bar_sent.set(0);
                self.ensure_sidebar();
                self.ensure_strip();
                self.layout();
                self.sync();
                return;
            }
            "language" => {
                // Nouvelle langue : on recharge la barre d'outils et les pages internes.
                self.lang = i18n::resolve(&self.store.lock().unwrap().settings.language);
                self.keys_js = keys_js(&self.store.lock().unwrap().settings);
                let _ = self.toolbar.load_html(&toolbar_html(&self.head(), &ui_keys(&self.keys_js)));
                let (r, g, b) = theme::background(&self.store.lock().unwrap().settings);
                self.host.window.set_background_color(Some((r, g, b, 255)));
                self.sidebar = None;
                self.ensure_sidebar();
                self.strip = None;
                self.ensure_strip();
                if let Some(v) = self.panel_views.get(&0) { let _ = v.reload(); }
                self.layout();
                // La barre d'outils repart de zéro : il faudra lui renvoyer la barre de favoris.
                self.bar_sent.set(0);
                for t in &self.tabs {
                    if let (Some(v), Some(_)) = (&t.view, internal_page(&t.url)) {
                        let _ = v.reload();
                    }
                }
                return;
            }
            _ => {}
        }
        if cmd == "videourl" {
            self.video_from_url(arg);
            return;
        }
        if cmd == "cleardata" {
            // La barre d'outils utilise le même profil que les onglets normaux, et elle est toujours là.
            let _ = self.toolbar.clear_all_browsing_data();
            for v in self.container_views() { let _ = v.clear_all_browsing_data(); }
            // Conteneurs sans page ouverte : leur dossier est supprimé.
            let open: std::collections::HashSet<String> = self
                .all_tabs()
                .filter(|t| t.view.is_some())
                .filter_map(|t| t.container.map(|c| c.to_string()))
                .collect();
            if let Ok(entries) = std::fs::read_dir(data_dir().join("containers")) {
                for e in entries.flatten() {
                    if !open.contains(&e.file_name().to_string_lossy().to_string()) {
                        let _ = std::fs::remove_dir_all(e.path());
                    }
                }
            }
            return;
        }
        let Some(dl) = self.store.lock().unwrap().download(id).cloned() else { return };
        match cmd {
            "open" => open_path(&dl.path, false),
            "show" => open_path(&dl.path, true),
            "cancel" if !dl.video.is_empty() => {
                let dir = std::path::PathBuf::from(&dl.path);
                if !video::cancel(id) {
                    video::discard(&dir, id);
                    self.store.lock().unwrap().finish_download(id, "canceled", None);
                }
                self.refresh_downloads_pages();
                self.sync();
            }
            "pause" | "resume" | "retry" | "restart" if !dl.video.is_empty() => {
                if cmd == "pause" {
                    video::pause(id);
                } else if !video::is_running(id) && dl.state != "done" {
                    if cmd == "restart" {
                        video::discard(std::path::Path::new(&dl.path), id);
                    }
                    self.resume_video(&dl);
                }
                self.refresh_downloads_pages();
                self.sync();
            }
            "cancel" => {
                let finished = if accel::cancel(id) {
                    false // le moteur s'arrête et efface son fichier en cours
                } else if dl.accel {
                    // En pause : on efface le fichier en cours.
                    accel::take_paused(id);
                    accel::discard(&dl.path);
                    true
                } else {
                    #[cfg(windows)]
                    let r = win::cancel_pending(id) || !win::cancel_download(id);
                    #[cfg(target_os = "linux")]
                    let r = !linux::cancel_download(id);
                    #[cfg(target_os = "macos")]
                    let r = true;
                    r
                };
                if finished {
                    self.store.lock().unwrap().finish_download(id, "canceled", None);
                }
                self.refresh_downloads_pages();
                self.sync();
            }
            "pause" | "resume" => {
                let pause = cmd == "pause";
                if dl.accel {
                    if pause {
                        accel::pause(id);
                    } else if !accel::is_running(id) {
                        self.resume_accel(&dl);
                    }
                } else {
                    #[cfg(windows)]
                    if win::pause_download(id, pause) {
                        self.store.lock().unwrap().set_download_paused(id, pause);
                    }
                }
                self.refresh_downloads_pages();
                self.sync();
            }
            "retry" if dl.accel && accel::has_resume(&dl.path) && !accel::is_running(id) => {
                self.resume_accel(&dl);
                self.refresh_downloads_pages();
                self.sync();
            }
            "restart" | "retry" => {
                if dl.accel {
                    accel::take_paused(id);
                    accel::discard(&dl.path);
                    if dl.state == "paused" {
                        self.store.lock().unwrap().finish_download(id, "canceled", None);
                    }
                }
                // Seulement une adresse web (jamais data:, file:, blob:… chargée comme une page).
                if !dl.url.starts_with("https://") && !dl.url.starts_with("http://") {
                    return;
                }
                // Relancer l'adresse démarre un nouveau téléchargement sans quitter la page, mais
                // jamais en dehors du mode d'où il vient : un téléchargement d'un onglet « autre pays »
                // ne repart que par Tor, celui d'un onglet privé seulement en privé.
                let Some(t) = self.current() else { return };
                let same_mode = if dl.tor { t.country.is_some() } else { !dl.private || t.private };
                if same_mode {
                    let url = self.vet(self.active, dl.url.clone());
                    let Some(t) = self.current() else { return };
                    adblock::expect_navigation(t.id);
                    if let Some(v) = &t.view { let _ = v.load_url(&url); }
                } else if dl.private && !dl.tor {
                    self.open_tab(Some(dl.url.clone()), true, Some(self.active));
                } else {
                    let text = self.tr("Ce téléchargement venait d'un onglet « autre pays » : relance-le depuis un onglet de ce type.", &[]);
                    self.show_info(text, vec![], Some(8));
                }
            }
            _ => {}
        }
    }
}

/// Reçoit les nouvelles du moteur de téléchargement accéléré (depuis ses fils) : met à jour la
/// liste des téléchargements et prévient la fenêtre.
pub fn accel_notify(store: Arc<Mutex<Store>>, proxy: EventLoopProxy<UserEvent>) -> accel::Notify {
    let proxy = Mutex::new(proxy);
    Arc::new(move |id, u| {
        let mut st = store.lock().unwrap();
        match u {
            accel::Update::Progress { received, total, speed, connections, parts } => st.accel_progress(id, received, total, speed, connections, &parts),
            accel::Update::Done(p) => st.finish_download(id, "done", Some(p)),
            accel::Update::Paused => st.set_download_paused(id, true),
            accel::Update::Canceled => st.finish_download(id, "canceled", None),
            accel::Update::Failed(e) => {
                let lang = i18n::resolve(&st.settings.language);
                st.set_download_error(id, errors::friendly(&lang, &e));
                st.finish_download(id, "failed", None);
            }
        }
        drop(st);
        let _ = proxy.lock().unwrap().send_event(UserEvent::Downloads);
    })
}

/// Ouvre un fichier avec le programme par défaut, ou l'affiche dans son dossier.
/// Types de fichiers qui peuvent lancer du code sur le PC : Lynxi demande avant de les garder
/// (SmartScreen d'Edge est coupé pour ne pas envoyer chaque téléchargement à Microsoft).
pub fn risky_file(path: &str) -> bool {
    const EXT: &[&str] = &[
        "exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "msp", "bat", "cmd", "com", "scr", "pif", "cpl", "ps1", "psm1",
        "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "url", "scf", "reg", "jar", "application", "appref-ms", "iso", "img",
        "vhd", "vhdx", "dll", "docm", "dotm", "xlsm", "xltm", "xlsb", "pptm", "potm", "ppsm", "sldm", "one", "udl", "ace", "daa", "hlp", "sys", "inf", "chm", "msc", "gadget", "xll", "library-ms", "settingcontent-ms", "search-ms",
        "vb", "ws", "wsc", "sct", "ps1xml", "ps2", "ps2xml", "psc1", "psc2", "psd1", "msh", "mst", "diagcab", "diagpkg", "rdp",
        "iqy", "oqy", "rqy", "slk", "website", "jnlp", "py", "pyw", "pyz", "pyzw", "ocx", "drv", "themepack", "deskthemepack",
        "theme", "xbap", "appinstaller", "cab", "ade", "adp", "mde", "accde", "wim", "xlam", "ppam", "msu", "cdxml", "xaml",
        "searchconnector-ms", "ppkg", "wsb", "vsto", "mdb", "accda", "accdr", "mda", "mdw", "mdt", "vhds",
        "osdx", "shb", "shs", "fxp", "prg", "crt", "der",
    ];
    // Ce qui s'installe ou se lance sur Mac et Linux.
    #[cfg(not(windows))]
    const UNIX: &[&str] = &[
        "deb", "rpm", "appimage", "flatpakref", "flatpakrepo", "snap", "run", "bin", "sh", "bash", "zsh", "desktop", "dmg", "pkg", "mpkg", "app",
        "command", "tool", "workflow", "action", "scpt", "applescript", "mobileconfig", "terminal", "webloc", "inetloc", "fileloc", "pl", "rb",
    ];
    #[cfg(windows)]
    const UNIX: &[&str] = &[];
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path).to_ascii_lowercase();
    let name = name.trim_end_matches(['.', ' ']);
    name.rsplit_once('.').map(|(_, e)| EXT.contains(&e) || UNIX.contains(&e)).unwrap_or(false)
}

fn open_path(path: &str, reveal: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer.exe");
        if reveal {
            c.raw_arg(format!("/select,\"{path}\""));
        } else {
            c.raw_arg(format!("\"{path}\""));
        }
        let _ = c.spawn();
    }
    #[cfg(not(windows))]
    {
        let p = std::path::Path::new(path);
        let target = if reveal { p.parent().unwrap_or(p) } else { p };
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let mut c = std::process::Command::new(opener);
        if reveal && cfg!(target_os = "macos") {
            c.arg("-R").arg(p); // le fichier sélectionné dans le Finder
        } else {
            c.arg(target);
        }
        let _ = c.spawn();
    }
}

/// Dossier des données : %LOCALAPPDATA%\Lynxi sous Windows, ~/.local/share/lynxi ailleurs.
/// Dossier des données du profil ouvert.
/// Le PC fonctionne-t-il sur batterie (portable débranché) ?
fn on_battery() -> bool {
    #[cfg(windows)]
    {
        let mut st = windows::Win32::System::Power::SYSTEM_POWER_STATUS::default();
        if unsafe { windows::Win32::System::Power::GetSystemPowerStatus(&mut st) }.is_ok() {
            return st.ACLineStatus == 0;
        }
        false
    }
    #[cfg(not(windows))]
    native::on_battery()
}

fn data_dir() -> std::path::PathBuf {
    let dir = profiles::dir_of(&base_dir(), profiles::current());
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Dossier principal de Lynxi (profil de base, liste des profils).
fn base_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(if cfg!(windows) { "Lynxi" } else { "lynxi" });
    // Anciens noms du navigateur (Lynxeye, RustFox) : le profil est repris tel quel.
    for name in if cfg!(windows) { ["Lynxeye", "RustFox"] } else { ["lynxeye", "rustfox"] } {
        let old = base.join(name);
        if !dir.exists() && old.is_dir() && std::fs::rename(&old, &dir).is_err() {
            // Dossier encore utilisé (ancienne version ouverte) : on continue avec l'ancien.
            return old;
        }
    }
    let _ = std::fs::create_dir_all(&dir);
    // Les autres utilisateurs de l'ordinateur ne doivent pas lire l'historique ni les cookies.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if std::fs::metadata(&dir).is_ok_and(|m| m.mode() & 0o077 != 0) {
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    dir
}

/// Version majeure du moteur (WebView2), pour les téléchargements que Lynxi fait lui-même.
fn chrome_major() -> &'static str {
    static MAJOR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    MAJOR.get_or_init(|| {
        let v = if cfg!(windows) { wry::webview_version().unwrap_or_default() } else { String::new() };
        let major = v.split('.').next().unwrap_or("").to_string();
        if major.parse::<u32>().is_ok() { major } else { "142".into() }
    })
}

/// Identification envoyée aux sites par ces téléchargements : la même que celle du moteur.
fn user_agent() -> String {
    format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{}.0.0.0 Safari/537.36", chrome_major())
}

/// Jeton aléatoire qui protège les pages internes (128 bits du générateur du système).
fn random_token() -> String {
    let mut b = [0u8; 16];
    if getrandom::getrandom(&mut b).is_err() {
        // Secours très improbable : clés aléatoires de la table de hachage, différentes à chaque fois.
        use std::hash::{BuildHasher, Hasher};
        for (i, c) in b.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(i as u64 ^ store::now() ^ std::process::id() as u64);
            c.copy_from_slice(&h.finish().to_le_bytes());
        }
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Comme dans Firefox : une adresse est ouverte, tout le reste est recherché.
fn resolve_input(input: &str, engine: &Engine) -> String {
    let s = input.trim();
    if s.is_empty() {
        return String::new();
    }
    let lower = s.to_ascii_lowercase();
    if let Some(page) = lower.strip_prefix("lynxi://") {
        let page = page.trim_end_matches('/');
        if pages::PAGES.contains(&page) {
            return internal_url(page);
        }
    }
    let has_scheme = ["http://", "https://", "file://", "about:", "data:"]
        .iter()
        .any(|p| lower.starts_with(p));
    if has_scheme {
        return s.to_string();
    }
    // Chemin d'un fichier du PC (« C:\Users\… ») : ouvert, jamais envoyé au moteur de recherche.
    if is_disk_path(s) {
        return instance::file_url(s);
    }
    match typed_scheme(s) {
        Some(scheme) => format!("{scheme}://{s}"),
        None => format!("{}{}", engine.search_url, url_encode(s)),
    }
}

/// « C:\… » ou « C:/… ».
fn is_disk_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
}

/// Texte tapé sans « http:// » : est-ce une adresse, et avec quel protocole ? Les appareils de la maison (box,
/// imprimante, NAS) n'ont en général pas de HTTPS.
fn typed_scheme(s: &str) -> Option<&'static str> {
    use std::net::{Ipv4Addr, Ipv6Addr};
    if s.contains(char::is_whitespace) {
        return None;
    }
    let authority = s.split(['/', '?', '#']).next().unwrap_or("");
    let more = authority.len() < s.len();
    let auth = match authority.rsplit_once('@') {
        // « jean@exemple.fr » : une adresse e-mail, pas un site.
        Some((user, _)) if !user.contains(':') && !more => return None,
        Some((_, a)) => a,
        None => authority,
    };
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()) => (h, true),
        _ => (auth, false),
    };
    let host = host.to_ascii_lowercase();
    if let Some(ip) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        let ip = ip.parse::<Ipv6Addr>().ok()?;
        let home = ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80;
        return Some(if home { "http" } else { "https" });
    }
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return Some(if ip.is_private() || ip.is_loopback() || ip.is_link_local() { "http" } else { "https" });
    }
    if host == "localhost" || (host.contains('.') && !host.starts_with('.') && is_local_host(&host)) {
        return Some("http").filter(|_| host.chars().any(|c| c.is_ascii_alphabetic()));
    }
    if !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return None;
    }
    // « node.js », « 3.14 » : pas une extension de site connue, donc une recherche (sauf avec un chemin ou un port).
    let known = psl::suffix(host.as_bytes()).is_some_and(|x| x.is_known());
    (known || more || port).then_some("https")
}

/// Le texte tapé est-il une recherche (et non une adresse) ? Seules les recherches partent vers
/// le moteur pour les suggestions : une adresse tapée (« https://… », « lynxi://… », « site.fr/page »)
/// reste sur l'ordinateur.
fn is_search_text(input: &str, engine: &Engine) -> bool {
    let lower = input.trim().to_ascii_lowercase();
    !lower.contains("://")
        && !["lynxi:", "about:", "data:", "file:", "view-source:"].iter().any(|p| lower.starts_with(p))
        // Début d'adresse (« 192.168.1 », « site.f ») ou adresse e-mail : gardés sur l'ordinateur aussi.
        && (lower.contains(char::is_whitespace) || !lower.contains(['.', '@']))
        && resolve_input(input, engine).starts_with(engine.search_url)
}

/// Encodage d'URL minimal (sans dépendance externe).
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Transforme une chaîne Rust en littéral JavaScript sûr.
fn js_str(s: &str) -> String {
    script_json(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()))
}

/// Script exécuté seulement si la page est encore sur ce site : elle a pu en changer depuis sa demande.
fn only_on(origin: &str, js: &str) -> String {
    format!("if (location.origin === {}) {{ {js} }}", js_str(origin))
}

/// JSON à placer dans un bloc <script> d'une page de l'interface : aucun texte venu d'un site
/// (titre d'onglet, de vidéo…) ne doit pouvoir fermer la balise (« </script> ») ni y ouvrir
/// un commentaire HTML. Les séparateurs de ligne Unicode sont aussi échappés.
fn script_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out
}

fn toolbar_html(head: &str, keys: &str) -> String {
    let options: String = ENGINES
        .iter()
        .map(|e| format!(r#"<option value="{}">{}</option>"#, e.id, e.name))
        .collect();
    include_str!("toolbar.html")
        .replace("{{ENGINES}}", &options)
        .replace("{{KEYS}}", keys)
        .replace("{{OS}}", std::env::consts::OS)
        .replace("{{I18N}}", head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commandes_des_pages() {
        // Une page ne connaît pas le secret : elle ne peut envoyer que les commandes sans conséquence.
        assert_eq!(page_command("key:fullscreen"), None);
        assert_eq!(page_command("key:new"), None);
        assert_eq!(page_command("key:escape"), Some("escape"));
        assert_eq!(page_command(&format!("key:{}fullscreen", page_key())), Some("fullscreen"));
        assert_eq!(page_command(&format!("key:{}quit", page_key())), None);
        assert_eq!(page_command("fullscreen"), None);
        let all = store::Settings { gestures: true, video_popout: true, autoplay: "block".into(), ..Default::default() };
        let js = keys_js(&all);
        assert!(js.contains(page_key()) && !js.contains("__PAGEKEY__") && !js.contains("__KEYMAP__"));
        assert!(!ui_keys(&js).contains(page_key()));
        assert!(!video_btn_js("fr").contains("__PAGEKEY__"));
    }

    #[test]
    fn noms_de_sites_tres_longs() {
        assert_eq!(shown_host("accounts.google.com"), "accounts.google.com");
        let s = shown_host(&format!("accounts.google.com.{}.pirate.fr", "a".repeat(60)));
        assert_eq!(host_end("accounts.google.com.pirate.fr", 14), "…com.pirate.fr");
        assert!(s.starts_with('…') && s.ends_with(".pirate.fr") && !s.contains("google") && s.chars().count() == 48);
    }

    #[test]
    fn images_des_sites() {
        let page = "https://site.fr/a";
        assert!(image_ok(page, "https://site.fr/favicon.ico") && image_ok(page, "https://cdn.exemple.com/i.png"));
        assert!(image_ok("http://192.168.1.1/", "http://192.168.1.1/favicon.ico"));
        for i in ["http://192.168.1.1/reboot", "https://192.168.1.1/", "http://cdn.exemple.com/i.png", "https://box.lan/i", "https://a:b@site.fr/i", "http://localhost:3000/x", ""] {
            assert!(!image_ok(page, i), "{i}");
        }
    }

    #[test]
    fn moteur_trop_ancien() {
        assert!(unsafe_engine("153.0.4234.10") && unsafe_engine("98.0.1.2"));
        assert!(!unsafe_engine("154.0.4300.1") && !unsafe_engine("159.0.4402.72") && !unsafe_engine("?"));
    }

    #[test]
    fn programmes_a_confirmer() {
        assert!(risky_file(r"C:\Users\a\Downloads\setup.exe"));
        assert!(risky_file("facture.pdf.EXE"));
        assert!(risky_file("script.ps1 . "));
        assert!(!risky_file(r"C:\Users\a\Downloads\photo.jpg"));
        assert!(!risky_file("document.pdf"));
        assert!(!risky_file("sans_extension"));
    }

    #[test]
    fn json_dans_un_script() {
        // Un titre de page ou de vidéo ne peut pas fermer la balise <script> des menus de Lynxi.
        let tabs = json!([{ "title": "</script><script>ipc.postMessage('openfile:x')</script>\u{2028}&" }]).to_string();
        let safe = script_json(&tabs);
        assert!(!safe.contains('<') && !safe.contains('>') && !safe.contains('&') && !safe.contains('\u{2028}'));
        let back: serde_json::Value = serde_json::from_str(&safe).unwrap();
        assert_eq!(back, serde_json::from_str::<serde_json::Value>(&tabs).unwrap());
        assert_eq!(js_str("a<b"), "\"a\\u003cb\"");
    }

    #[test]
    fn messages_de_l_interface() {
        let ok = |u: &str| u.parse::<wry::http::Uri>().map(|u| chrome_uri(&u)).unwrap_or(false);
        assert!(ok("about:blank"));
        for bad in ["https://exemple.fr/", "http://lynxi.localhost/settings", "file:///C:/x.html", "javascript:alert(1)",
            "chrome-extension://abcdefghijklmnopabcdefghijklmnop/popup.html", "lynxi://localhost/settings", "data:text/html,x"] {
            assert!(!ok(bad), "{bad}");
        }
    }

    #[test]
    fn adresses_locales() {
        assert!(is_local_host("http://localhost/x"));
        assert!(is_local_host("http://192.168.1.1/"));
        assert!(is_local_host("http://example.com:8080/"));
        assert!(is_local_host("http://nas.local/"));
        assert!(is_local_host("http://lynxi.localhost/settings"));
        assert!(is_local_host("http://router/"));
        assert!(!is_local_host("http://example.com/page"));
        assert!(!is_local_host("http://user@www.wikipedia.org/"));
    }

    #[test]
    fn options_du_moteur() {
        let mut s = store::Settings::default();
        let a = engine_args(&s);
        assert!(a.contains("--force-webrtc-ip-handling-policy=default_public_interface_only"));
        assert!(a.contains("DnsOverHttps:Fallback/true/Templates/https%3A%2F%2Fdns.quad9.net%2Fdns-query"));
        assert_eq!(a.matches("--enable-features=").count(), 1);
        // Le moteur ne garde que la dernière liste : le son du partage d'écran en dépend.
        assert_eq!(a.matches("--disable-features=").count(), 1);
        assert!(a.contains("AudioServiceOutOfProcess"));
        assert_eq!(a.matches("--js-flags=").count(), 1);
        s.doh = "off".into();
        s.block_third_party_cookies = false;
        assert!(!engine_args(&s).contains("--enable-features"));
        s.eco = false;
        assert!(!engine_args(&s).contains("--js-flags"));
    }

    #[test]
    fn adresses_et_recherches() {
        let g = &ENGINES[0];
        assert_eq!(resolve_input("rust-lang.org", g), "https://rust-lang.org");
        assert_eq!(resolve_input("https://a.fr/x", g), "https://a.fr/x");
        assert_eq!(resolve_input("localhost:8080", g), "http://localhost:8080");
        assert_eq!(resolve_input("lynxi://history", g), internal_url("history"));
        assert_eq!(
            resolve_input("météo paris", g),
            "https://www.google.com/search?client=firefox-b-d&q=m%C3%A9t%C3%A9o+paris"
        );
        assert!(is_search_text("météo paris", g));
        assert!(is_search_text("github", g));
        assert!(!is_search_text("lynxi://setti", g));
        assert!(!is_search_text("https://github.com/a", g));
        assert!(!is_search_text("github.com/spkyspp", g));
        assert!(!is_search_text("localhost:8080", g));
        assert_eq!(js_str("a\"b</script>"), "\"a\\\"b\\u003c/script\\u003e\"");
        assert_eq!(display_url(&internal_url("newtab")), "");
        assert_eq!(display_url(&internal_url("downloads")), "lynxi://downloads");
        // Box, NAS et appareils de la maison : http. Le reste d'Internet : https.
        for (typed, url) in [
            ("192.168.1.1", "http://192.168.1.1"), ("192.168.1.1:8080/x", "http://192.168.1.1:8080/x"), ("127.0.0.1:3000", "http://127.0.0.1:3000"),
            ("nas.local", "http://nas.local"), ("[::1]:3000", "http://[::1]:3000"), ("LOCALHOST", "http://LOCALHOST"),
            ("8.8.8.8", "https://8.8.8.8"), ("exemple.fr:8443", "https://exemple.fr:8443"), ("Exemple.FR", "https://Exemple.FR"),
            ("bbc.co.uk/news?a=b", "https://bbc.co.uk/news?a=b"), ("moi:secret@exemple.fr", "https://moi:secret@exemple.fr"),
            ("https://jean@exemple.fr", "https://jean@exemple.fr"), ("intranet.entreprise/x", "https://intranet.entreprise/x"),
        ] {
            assert_eq!(resolve_input(typed, g), url, "{typed}");
        }
        // Ni adresses, ni sites : recherchés.
        for typed in ["node.js", "3.14", "jean.dupont@exemple.fr", "localhostile", "main.rs.bak", "192.168.1", "...", "a:b"] {
            assert!(resolve_input(typed, g).starts_with(g.search_url), "{typed}");
        }
        assert!(resolve_input(r"C:\Mes documents\a#1.pdf", g).starts_with("file:///C:/Mes%20documents/a%231.pdf"));
        assert!(!is_search_text("192.168.1", g) && !is_search_text("jean@exemple", g) && !is_search_text(r"C:\Users\moi", g));
        assert!(is_search_text("qui est M. Dupont", g));
        // Anciennes adresses (RustFox) encore reconnues.
        assert_eq!(internal_page("http://rustfox.localhost/settings"), Some("settings"));
    }

    #[test]
    fn stockage() {
        let dir = std::env::temp_dir().join(format!("lynxi-test-stockage-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut s = Store::open(dir.clone());
        assert!(s.toggle_bookmark("https://a.fr", "A", ""));
        s.add_visit("https://a.fr", "A");
        s.add_visit("https://b.fr", "");
        s.set_visit_title("https://b.fr", "B");
        let id = s.start_download("https://a.fr/f.zip".into(), "/tmp/f.zip".into(), 100, false, false);
        s.download_progress(id, 50, 100);
        assert_eq!(s.download_summary(), (1, 0.5));
        s.finish_download(id, "done", None);
        s.settings.engine = "qwant".into();
        s.save_settings();
        // L'historique est enregistré plus tard, en arrière-plan (comme le fait la boucle principale).
        assert!(s.history_dirty());
        s.flush_history();
        assert!(!s.history_dirty());
        store::flush_writes();
        let s2 = Store::open(dir.clone());
        assert!(s2.is_bookmarked("https://a.fr"));
        assert_eq!(s2.history.len(), 2);
        assert_eq!(s2.history[0].title, "B");
        assert_eq!(s2.settings.engine, "qwant");
        assert_eq!(s2.downloads[0].state, "done");
        let _ = std::fs::remove_dir_all(dir);
    }
}
