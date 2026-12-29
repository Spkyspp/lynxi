// Pages internes lynxi:// (nouvel onglet, historique, favoris, téléchargements).
// Elles sont servies par un protocole personnalisé et lisent leurs données
// via /api/…, protégé par un jeton secret pour que les sites web n'y aient pas accès.

use crate::passwords::Vault;
use crate::store::Store;
use crate::{UserEvent, ENGINES};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;
use wry::http::{header::CONTENT_TYPE, Request, Response};

pub const SCHEME: &str = "lynxi";
/// Le lecteur PDF a sa propre adresse : un PDF piégé qui prendrait le contrôle du lecteur ne pourrait lire
/// ni les mots de passe ni les réglages (faille « MyFlaw » d'Opera, failles de PDF.js).
pub const PDF_SCHEME: &str = "lynxipdf";
pub const PAGES: &[&str] = &["newtab", "history", "bookmarks", "downloads", "settings", "passwords", "privacy", "extensions", "tasks", "welcome", "reading", "profiles", "country", "notes", "danger"];

/// Adresse réelle d'une page interne (WebView2 la sert en http://lynxi.localhost/).
pub fn internal_url(page: &str) -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.localhost/{page}")
    } else {
        format!("{SCHEME}://localhost/{page}")
    }
}

/// Adresse d'un fichier du lecteur PDF.
pub fn pdf_url(path: &str) -> String {
    if cfg!(windows) {
        format!("http://{PDF_SCHEME}.localhost/{path}")
    } else {
        format!("{PDF_SCHEME}://localhost/{path}")
    }
}

/// Adresse servie par Lynxi lui-même (pages internes, lecteur PDF) : un site n'a rien à y ouvrir.
pub fn own_address(url: &str) -> bool {
    internal_page(url).is_some() || [SCHEME, PDF_SCHEME].iter().any(|s| {
        url.get(..s.len() + 3).is_some_and(|p| p.eq_ignore_ascii_case(&format!("{s}://"))) || crate::adblock::host_of(url) == format!("{s}.localhost")
    })
}

/// Pages internes sans rien de secret, affichées dans la même vue que les sites.
const OPEN_PAGES: &[&str] = &["newtab", "danger", "country"];

/// Page interne qui montre ou change des données de l'utilisateur (mots de passe, réglages, historique…). Elle a son
/// propre profil du moteur, sans extensions : une extension autorisée « sur tous les sites » ne peut ni la lire ni
/// s'en servir (faille « CrossBarking » d'Opera).
pub fn guarded(url: &str) -> bool {
    internal_page(url).is_some_and(|p| p != "pdf" && !OPEN_PAGES.contains(&p))
}

/// Si l'adresse est une page interne, renvoie son nom.
pub fn internal_page(url: &str) -> Option<&str> {
    if url.strip_prefix(&pdf_url("")).is_some_and(|r| r.starts_with("pdfjs/")) {
        return Some("pdf");
    }
    let rest = url
        .strip_prefix(&format!("http://{SCHEME}.localhost/"))
        .or_else(|| url.strip_prefix(&format!("{SCHEME}://localhost/")))
        // Adresses de l'ancien nom (RustFox), encore présentes dans les sessions enregistrées.
        .or_else(|| url.strip_prefix("http://rustfox.localhost/"))
        .or_else(|| url.strip_prefix("rustfox://localhost/"))
        .or_else(|| url.strip_prefix("http://lynxeye.localhost/"))
        .or_else(|| url.strip_prefix("lynxeye://localhost/"))?;
    let page = rest.split(['?', '#']).next().unwrap_or("");
    // Lecteur PDF des versions d'avant, encore présent dans les sessions enregistrées.
    if page.starts_with("pdfjs/") {
        return Some("pdf");
    }
    PAGES.iter().find(|p| **p == page).copied()
}

/// Adresse affichée dans la barre : « lynxi://history », vide pour le nouvel onglet.
pub fn display_url(url: &str) -> String {
    match internal_page(url) {
        Some("newtab") | Some("country") => String::new(),
        // Lecteur PDF : on affiche l'adresse du document (celle d'un lecteur ouvert par Lynxi, sinon la vraie).
        Some("pdf") => crate::pdfviewer::original(url).unwrap_or_else(|| url.to_string()),
        Some(p) => format!("{SCHEME}://{p}"),
        None if url == "about:blank" => String::new(),
        None => url.to_string(),
    }
}

pub type Resp = Response<Cow<'static, [u8]>>;

/// Décodage des %XX d'une adresse.
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 3 <= b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Encodage d'une adresse pour la mettre dans une autre (tout sauf les lettres et les chiffres).
pub fn percent_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Dossier proposé pour la synchronisation : OneDrive s'il existe, sinon Documents.
fn suggested_sync_dir() -> String {
    let base = std::env::var_os("OneDrive")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| std::path::PathBuf::from(h).join("Documents")))
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
    base.map(|b| b.join("Lynxi Sync").display().to_string()).unwrap_or_default()
}

/// Type d'une image d'après ses premiers octets.
fn image_mime(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if b.starts_with(&[0xFF, 0xD8]) {
        Some("image/jpeg")
    } else if b.starts_with(b"GIF8") {
        Some("image/gif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Ce qu'une page interne a le droit de charger : seuls ses propres scripts s'exécutent (`nonce` tiré à chaque
/// ouverture), même si le titre ou l'adresse d'un site arrivait à y glisser du code.
fn page_policy(nonce: &str) -> String {
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; img-src 'self' data: https: http:; \
         connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

/// Lecteur PDF : aucun contact avec un autre site, même si un PDF piégé y exécutait du code.
const PDF_POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self' blob:; \
    style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; media-src blob:; font-src 'self' data: blob:; \
    connect-src 'self' blob: data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

fn with_policy(mut r: Resp, policy: &str) -> Resp {
    if let Ok(v) = policy.parse() {
        r.headers_mut().insert("Content-Security-Policy", v);
    }
    r
}

/// La demande vise-t-elle bien l'adresse de Lynxi ? Le moteur transmet tout ce qui commence par « http://lynxi. » :
/// sans ce tri, « http://lynxi.site-pirate.com/passwords » recevrait la vraie page des mots de passe.
fn addressed_to_us(req: &Request<Vec<u8>>) -> bool {
    req.uri().authority().is_some_and(|a| a.as_str() == "localhost")
}

pub fn respond(status: u16, mime: &str, body: Vec<u8>) -> Resp {
    Response::builder()
        .status(status)
        .header(CONTENT_TYPE, mime)
        .header("Cache-Control", "no-store")
        // Un site ne peut ni afficher une page de Lynxi dans un cadre invisible (pour faire cliquer
        // sur « Désactiver le bloqueur » ou « Exporter les mots de passe » sans le savoir), ni charger ses fichiers.
        .header("X-Frame-Options", "DENY")
        .header("Content-Security-Policy", "default-src 'none'; frame-ancestors 'none'")
        .header("X-Content-Type-Options", "nosniff")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("Referrer-Policy", "no-referrer")
        .body(Cow::Owned(body))
        .unwrap()
}

fn json_resp(v: Value) -> Resp {
    respond(200, "application/json", v.to_string().into_bytes())
}

/// Lecteur PDF : ses fichiers, et le document que Lynxi télécharge en arrière-plan (la fenêtre reste fluide).
pub fn pdf_handler() -> impl Fn(wry::WebViewId, Request<Vec<u8>>, wry::RequestAsyncResponder) + 'static {
    move |_id, req, responder| {
        if !addressed_to_us(&req) {
            return responder.respond(respond(404, "text/plain", b"introuvable".to_vec()));
        }
        if let Some(f) = req.uri().path().strip_prefix("/pdfjs/") {
            return responder.respond(match crate::pdfviewer::file(f) {
                Some(data) => with_policy(respond(200, crate::pdfviewer::mime(f), data), PDF_POLICY),
                None => respond(404, "text/plain", b"introuvable".to_vec()),
            });
        }
        if req.uri().path() != "/pdf-file" {
            return responder.respond(respond(404, "text/plain", b"introuvable".to_vec()));
        }
        // Sans la clé de ce document, rien n'est téléchargé : sinon un site ouvert dans un onglet « autre pays »
        // pourrait faire contacter son serveur par Lynxi, sans Tor, et un PDF piégé lire les autres PDF du PC.
        let (key, url) = crate::pdfviewer::request_params(&req.uri().to_string());
        let ok = key == crate::pdfviewer::key(&url);
        std::thread::spawn(move || {
            responder.respond(match ok.then(|| crate::pdfviewer::fetch(&url)) {
                None => respond(403, "text/plain", b"interdit".to_vec()),
                Some(Ok(data)) => {
                    let mut r = respond(200, "application/pdf", data);
                    if let Ok(v) = format!("inline; filename=\"{}\"", crate::pdfviewer::file_name(&url)).parse() {
                        r.headers_mut().insert("content-disposition", v);
                    }
                    r
                }
                Some(Err(e)) => respond(502, "text/plain", e.into_bytes()),
            });
        });
    }
}

/// Pages internes. `full` : cette vue a le droit d'afficher les pages protégées (voir `guarded`) et de s'en servir ;
/// une vue qui affiche des sites n'a que le nouvel onglet, l'avertissement et le choix du pays.
pub fn handler(
    full: bool,
    store: Arc<Mutex<Store>>,
    vault: Arc<Mutex<Vault>>,
    token: String,
    proxy: Arc<Mutex<EventLoopProxy<UserEvent>>>,
) -> impl Fn(wry::WebViewId, Request<Vec<u8>>) -> Resp + Send + Sync + 'static {
    move |_id, req| {
        let path = req.uri().path().trim_start_matches('/').to_string();
        #[cfg(debug_assertions)]
        eprintln!("page interne : {path}");

        if !addressed_to_us(&req) {
            return respond(404, "text/plain", b"introuvable".to_vec());
        }
        // Le navigateur indique d'où vient la demande : une demande venant d'ailleurs (site, extension)
        // est refusée, même si elle connaissait le jeton.
        let header = |name: &str| req.headers().get(name).and_then(|v| v.to_str().ok()).map(|v| v.to_ascii_lowercase());
        if let Some(api) = path.strip_prefix("api/") {
            let foreign_site = header("sec-fetch-site").is_some_and(|s| s != "same-origin");
            let foreign_origin = header("origin").is_some_and(|o| o != "http://lynxi.localhost" && o != "https://lynxi.localhost" && o != "lynxi://localhost");
            let ok = !foreign_site && !foreign_origin
                && req.headers().get("x-token").and_then(|v| v.to_str().ok()) == Some(token.as_str());
            if !ok || !(full || ["newtab", "tor", "action"].contains(&api)) {
                return respond(403, "text/plain", b"interdit".to_vec());
            }
            // Recherche dans le texte des pages visitées (index local, voir fts.rs).
            if api == "pagesearch" {
                if !store.lock().unwrap().settings.history_fts {
                    return json_resp(json!([]));
                }
                let q = req.uri().query().and_then(|q| q.split('&').find_map(|p| p.strip_prefix("q="))).map(percent_decode).unwrap_or_default();
                let rows: Vec<_> = crate::fts::search(&q, 30).into_iter().map(|(url, title, snip, time)| json!({ "url": url, "title": title, "snip": snip, "time": time })).collect();
                return json_resp(json!(rows));
            }
            let mut st = store.lock().unwrap();
            return match api {
                "newtab" => {
                    let e = ENGINES.iter().find(|e| e.id == st.settings.engine).unwrap_or(&ENGINES[0]);
                    let bm: Vec<_> = if st.settings.newtab_tiles { st.bookmarks.iter().take(12).collect() } else { Vec::new() };
                    let s = &st.settings;
                    let wallpaper = match s.wallpaper.as_str() {
                        "custom" => format!("url('/wallpaper?v={}') center / cover no-repeat", s.wallpaper_ver),
                        w => crate::theme::WALLPAPERS.iter().find(|x| x.0 == w).map(|x| x.2.to_string()).unwrap_or_default(),
                    };
                    json_resp(json!({ "engine": { "name": e.name, "url": e.search_url }, "bookmarks": bm, "tiles": st.settings.newtab_tiles, "blocked": st.privacy.blocked,
                                      "wallpaper": wallpaper, "dim": s.wallpaper_dim.min(80) }))
                }
                "history" => json_resp(json!(st.history)),
                "tasks" => json_resp(st.tasks.clone()),
                "notes" => json_resp(json!({ "text": st.notes.text })),
                "reading" => json_resp(json!(st.reading)),
                "tor" => {
                    let e = ENGINES.iter().find(|e| e.id == st.settings.engine).unwrap_or(&ENGINES[0]);
                    let mut v = st.tor_status.clone();
                    v["engine"] = json!({ "name": e.name, "url": e.search_url });
                    json_resp(v)
                }
                "profiles" => json_resp(json!({
                    "list": crate::profiles::list(&crate::base_dir()),
                    "current": crate::profiles::current(),
                    "colors": crate::profiles::COLORS,
                })),
                "extensions" => {
                    let lang = crate::i18n::resolve(&st.settings.language);
                    let list: Vec<_> = crate::extensions::installed(&crate::extensions_dir(), &lang)
                        .into_iter()
                        .map(|e| {
                            let on = st.ext_loaded.iter().find(|l| l.0 == e.id).map(|l| l.2);
                            json!({ "ext": e, "loaded": on.is_some(), "enabled": on.unwrap_or(false) })
                        })
                        .collect();
                    let suggested: Vec<_> = crate::extensions::SUGGESTED.iter().map(|(id, n, d)| json!([id, n, d])).collect();
                    json_resp(json!({ "supported": cfg!(windows), "installed": list, "suggested": suggested, "status": st.ext_status }))
                }
                "privacy" => {
                    let mut hosts: Vec<_> = st.privacy.hosts.iter().collect();
                    hosts.sort_by(|a, b| b.1.cmp(a.1));
                    hosts.truncate(15);
                    let s = &st.settings;
                    let doh = crate::DOH.iter().find(|d| d.0 == s.doh).map(|d| d.1).unwrap_or("");
                    let mut protections = vec![
                        json!(["Sites dangereux bloqués", s.threats]),
                        json!(["Bloqueur de pubs et de traqueurs", s.adblock]),
                        json!([format!("Protection contre le pistage : {}", match s.tracking.as_str() { "balanced" => "Équilibrée", "basic" => "De base", "off" => "Désactivée", _ => "Stricte" }), s.tracking != "off"]),
                        json!(["Cookies tiers bloqués", s.block_third_party_cookies]),
                        json!(["HTTPS uniquement", s.https_only]),
                        json!([format!("DNS sécurisé : {doh}"), s.doh != "off"]),
                        json!(["Adresse IP protégée (WebRTC)", s.webrtc_protect]),
                        json!(["Bandeaux de cookies refusés automatiquement", s.cookie_banners]),
                        json!(["Liens nettoyés des paramètres de pistage", s.clean_links]),
                        json!(["Global Privacy Control envoyé", s.gpc]),
                        json!(["Protection contre l'empreinte", s.fingerprint]),
                        json!(["Effacer les cookies des sites fermés", s.cookie_autodelete]),
                        json!(["Données effacées à la fermeture", s.clear_on_exit]),
                    ];
                    // Ce que Lynxi ne sait pas faire avec WebKit n'est pas annoncé.
                    if !cfg!(windows) {
                        protections.retain(|p| {
                            let name = p[0].as_str().unwrap_or("");
                            !["DNS sécurisé", "Adresse IP protégée", "Effacer les cookies des sites"].iter().any(|n| name.starts_with(n))
                        });
                    }
                    json_resp(json!({
                        "since": st.privacy.since, "blocked": st.privacy.blocked, "upgrades": st.privacy.upgrades,
                        "banners": st.privacy.banners, "cleaned": st.privacy.cleaned, "threats": st.privacy.threats, "hosts": hosts,
                        "protections": protections,
                    }))
                }
                // Codes de validation en deux étapes du moment (page Mots de passe) : { id: [code, secondes restantes] }.
                "totp" => {
                    let v = vault.lock().unwrap();
                    let codes: serde_json::Map<String, Value> = v.logins.iter()
                        .filter(|l| !l.totp.is_empty())
                        .filter_map(|l| crate::totp::now(&l.totp).map(|(c, left)| (l.id.to_string(), json!([c, left]))))
                        .collect();
                    json_resp(Value::Object(codes))
                }
                "passwords" => {
                    let v = vault.lock().unwrap();
                    let mut list: Vec<_> = v.logins.iter().collect();
                    list.sort_by(|a, b| a.origin.cmp(&b.origin).then(a.username.cmp(&b.username)));
                    json_resp(json!({ "logins": list, "never": st.settings.pw_never, "enabled": st.settings.passwords }))
                }
                // Import des connexions (cookies) : null tant que Lynxi n'a pas fini.
                "cookie-status" => json_resp(crate::cookies::STATUS.lock().unwrap().clone().unwrap_or(Value::Null)),
                // Bilan de sécurité des mots de passe (fuites, réutilisés, faibles).
                "pw-report" => json_resp(crate::pwcheck::REPORT.lock().unwrap().clone().unwrap_or(Value::Null)),
                "pwexport" => respond(200, "text/csv; charset=utf-8", vault.lock().unwrap().export_csv().into_bytes()),
                "bookmarks" => json_resp(json!(st.bookmarks)),
                "downloads" => json_resp(json!(st.downloads)),
                "settings" => {
                    let engines: Vec<_> = ENGINES.iter().map(|e| json!({ "id": e.id, "name": e.name })).collect();
                    json_resp(json!({
                        "languages": crate::i18n::languages(),
                        "themes": crate::theme::themes(),
                        "importSources": crate::importer::detect(),
                        "accents": crate::theme::accents(),
                        "fonts": crate::theme::FONTS.iter().map(|f| json!([f.0, f.1, f.2])).collect::<Vec<_>>(),
                        "wallpapers": crate::theme::WALLPAPERS.iter().map(|w| json!([w.0, w.1, w.2])).collect::<Vec<_>>(),
                        "settings": st.settings,
                        "threatCount": crate::threats::count(),
                        "engines": engines,
                        "version": env!("CARGO_PKG_VERSION"),
                        // Mises à jour : seulement la version Windows (installée avec l'installateur).
                        "updates": cfg!(windows),
                        // Navigateur par défaut : null si on ne peut pas le changer.
                        "defaultBrowser": crate::is_default_browser(),
                        // Rapport à joindre à un signalement (versions et dernier plantage, rien de personnel).
                        "report": crate::crash::report(&crate::data_dir(), &crate::i18n::resolve(&st.settings.language)),
                        "counts": { "history": st.history.len(), "bookmarks": st.bookmarks.len() },
                        "doh": crate::DOH.iter().map(|d| json!([d.0, d.1])).collect::<Vec<_>>(),
                        "blocked": st.privacy.blocked,
                        "shortcuts": crate::SHORTCUTS.iter().map(|(a, n, d)| json!([a, n, if cfg!(target_os = "macos") { crate::i18n::mac_keys(d) } else { d.to_string() }])).collect::<Vec<_>>(),
                        "sync": {
                            "status": st.sync_status,
                            "suggested": suggested_sync_dir(),
                        },
                        "filters": {
                            "lists": crate::filters::LISTS.iter().map(|(id, name, _)| json!([id, name])).collect::<Vec<_>>(),
                            "regional": crate::filters::regional_name(&crate::i18n::resolve(&st.settings.language)),
                            "rules": crate::filters::info().0,
                            "updated": crate::filters::info().1,
                            "status": crate::filters::info().2,
                        },
                    }))
                }
                "action" => {
                    let mut a: Value = serde_json::from_slice(req.body()).unwrap_or(Value::Null);
                    if a.is_null() {
                        // Corps vide : paramètres recopiés dans l'adresse (?d=…).
                        if let Some(d) = req.uri().query().and_then(|q| q.strip_prefix("d=")) {
                            a = serde_json::from_str(&percent_decode(d)).unwrap_or(Value::Null);
                        }
                    }
                    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let n = |k: &str| a.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
                    if !full && !["danger-allow", "tor-country"].contains(&s("cmd").as_str()) {
                        return respond(403, "text/plain", b"interdit".to_vec());
                    }
                    match s("cmd").as_str() {
                        "set-keep" => {
                            // Un site par ligne : on garde le nom de domaine seul (sans https://, www., chemin).
                            let mut keep: Vec<String> = s("value")
                                .lines()
                                .map(|l| {
                                    let l = l.trim().to_ascii_lowercase();
                                    let l = l.split("://").last().unwrap_or("").to_string();
                                    let l = l.split(['/', '?', '#', ':']).next().unwrap_or("").trim_start_matches("www.").to_string();
                                    l
                                })
                                .filter(|l| !l.is_empty() && l.len() <= 253 && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                                .collect();
                            keep.sort();
                            keep.dedup();
                            st.settings.cookie_keep = keep;
                            st.save_settings();
                            return json_resp(json!({ "ok": true }));
                        }
                        "set-containers" => {
                            let list = a.get("list").and_then(|l| l.as_array()).cloned().unwrap_or_default();
                            let mut next = st.settings.containers.iter().map(|c| c.id).max().unwrap_or(0) + 1;
                            let mut out: Vec<crate::store::Container> = Vec::new();
                            for c in list.iter().take(30) {
                                let name: String = c["name"].as_str().unwrap_or("").trim().chars().take(40).collect();
                                let color = c["color"].as_str().unwrap_or("").to_string();
                                let color = if crate::theme::valid_hex(&color) { color } else { "#8e8c86".into() };
                                let mut id = c["id"].as_u64().unwrap_or(0) as u32;
                                if id == 0 || out.iter().any(|o| o.id == id) {
                                    id = next;
                                    next += 1;
                                }
                                // Nom vide : on garde l'ancien.
                                let name = if name.is_empty() {
                                    st.settings.containers.iter().find(|o| o.id == id).map(|o| o.name.clone()).unwrap_or_else(|| "Conteneur".into())
                                } else {
                                    name
                                };
                                out.push(crate::store::Container { id, name, color });
                            }
                            st.settings.containers = out;
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Refresh);
                            return json_resp(json!({ "ok": true }));
                        }
                        "set-dl" => {
                            let c = n("connections") as u32;
                            if [2, 4, 8, 16].contains(&c) {
                                st.settings.dl_connections = c;
                            }
                            let limit = (n("limit") as u32).min(1_048_576);
                            st.settings.dl_limit_kb = limit;
                            crate::accel::set_limit(limit as u64 * 1024);
                            st.save_settings();
                            return json_resp(json!({ "ok": true }));
                        }
                        "set-ram" => {
                            let v = n("value") as u32;
                            st.settings.ram_limit_mb = if v == 0 { 0 } else { v.clamp(512, 65_536) };
                            st.save_settings();
                            return json_resp(json!({ "ok": true }));
                        }
                        "crash-github" => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("crashgithub:0".into()));
                            return json_resp(json!({ "ok": true }));
                        }
                        "update-check" => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("updatecheck:0".into()));
                            return json_resp(json!({ "ok": true }));
                        }
                        "pw-check" => {
                            drop(st);
                            crate::pwcheck::start(vault.clone());
                            return json_resp(json!({ "ok": true }));
                        }
                        "set-default" => {
                            #[cfg(windows)]
                            crate::win::open_default_apps();
                            return json_resp(json!({ "ok": true }));
                        }
                        "pw-update" => {
                            let ok = vault.lock().unwrap().update(n("id"), &s("origin"), &s("username"), &s("password"), &s("totp"));
                            return json_resp(json!({ "ok": ok }));
                        }
                        "import" => {
                            let res = crate::importer::import(&s("source"), a["bookmarks"] == true, a["history"] == true, &mut st);
                            let lang = crate::i18n::resolve(&st.settings.language);
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("refresh:0".into()));
                            return json_resp(match res {
                                Ok((b, h)) => json!({ "ok": true, "bookmarks": b, "history": h }),
                                Err(e) => json!({ "ok": false, "error": crate::errors::friendly(&lang, &e) }),
                            });
                        }
                        // Connexions aux sites (cookies) d'un autre navigateur : d'abord la liste des
                        // sites (sans aucune valeur de cookie), puis l'import des sites cochés.
                        "cookie-scan" => {
                            let lang = crate::i18n::resolve(&st.settings.language);
                            drop(st);
                            return json_resp(match crate::cookies::read(&s("source"), None) {
                                Ok(r) => json!({ "ok": true, "sites": crate::cookies::sites(&r), "protected": r.protected }),
                                Err(e) => json!({ "ok": false, "error": e.message(&lang) }),
                            });
                        }
                        "cookie-import" => {
                            let lang = crate::i18n::resolve(&st.settings.language);
                            drop(st);
                            let sites: std::collections::HashSet<String> =
                                a["sites"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(str::to_string).collect();
                            if sites.is_empty() {
                                return json_resp(json!({ "ok": false, "error": crate::i18n::tr(&lang, "Coche au moins un site.", &[]) }));
                            }
                            return json_resp(match crate::cookies::read(&s("source"), Some(&sites)) {
                                Ok(r) => {
                                    *crate::cookies::STATUS.lock().unwrap() = None;
                                    let found = r.cookies.len();
                                    let _ = proxy.lock().unwrap().send_event(UserEvent::ImportCookies(Arc::new(Mutex::new(r.cookies))));
                                    json!({ "ok": true, "found": found })
                                }
                                Err(e) => json!({ "ok": false, "error": e.message(&lang) }),
                            });
                        }
                        // Fichier de favoris HTML (exporté depuis n'importe quel navigateur).
                        "import-html" => {
                            let list = crate::importer::html_bookmarks(&s("html"));
                            let found = list.len();
                            let added = st.import_bookmarks(list);
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("refresh:0".into()));
                            return json_resp(json!({ "ok": found > 0, "bookmarks": added, "found": found }));
                        }
                        "pw-delete" => vault.lock().unwrap().remove(n("id")),
                        "pw-import" => {
                            let count = vault.lock().unwrap().import_csv(&s("csv"));
                            return json_resp(json!({ "ok": true, "count": count }));
                        }
                        "never-remove" => {
                            let o = s("value");
                            st.settings.pw_never.retain(|x| *x != o);
                            st.save_settings();
                        }
                        "delete-visit" => {
                            st.delete_visit(&s("url"), n("time"));
                            if !st.history.iter().any(|v| v.url == s("url")) {
                                crate::fts::remove(&s("url"));
                            }
                        }
                        "clear-history" => {
                            st.clear_history_everywhere();
                            crate::fts::clear();
                        }
                        "remove-bookmark" => {
                            st.remove_bookmark(&s("url"));
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Refresh);
                        }
                        "clear-downloads" => st.clear_finished_downloads(),
                        "set-engine" => {
                            let id = s("value");
                            if ENGINES.iter().any(|e| e.id == id) {
                                st.settings.engine = id;
                                st.save_settings();
                            }
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Refresh);
                        }
                        "set-theme" => {
                            let (t, a) = (s("theme"), s("accent"));
                            if crate::theme::themes().iter().any(|x| x.0 == t) {
                                st.settings.theme = t;
                            }
                            if crate::theme::accents().iter().any(|x| x.0 == a) {
                                st.settings.accent = a;
                                st.settings.accent_custom.clear();
                            }
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("language:0".into()));
                        }
                        "set-language" => {
                            let v = s("value");
                            if v == "auto" || crate::i18n::languages().iter().any(|(c, _)| *c == v) {
                                st.settings.language = v;
                                st.save_settings();
                            }
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("language:0".into()));
                        }
                        // Personnalisation (style Opera GX).
                        "set-style" => {
                            let key = s("key");
                            let v = a.get("value").cloned().unwrap_or_default();
                            let text = v.as_str().unwrap_or("").to_string();
                            let num = v.as_u64().unwrap_or(0) as u32;
                            let cfg = &mut st.settings;
                            // Ce qui change l'interface la recharge ; le reste s'applique aux nouvelles pages.
                            let reload = match key.as_str() {
                                "accent_custom" if text.is_empty() || crate::theme::valid_hex(&text) => { cfg.accent_custom = text; "language" }
                                "theme_custom" if crate::theme::valid_hex(&text) => { cfg.theme_custom = text; cfg.theme = "custom".into(); "language" }
                                "corners" if ["round", "square"].contains(&text.as_str()) => { cfg.corners = text; "language" }
                                "ui_font" if crate::theme::FONTS.iter().any(|f| f.0 == text) => { cfg.ui_font = text; "language" }
                                "ui_sounds" => { cfg.ui_sounds = v.as_bool().unwrap_or(false); "language" }
                                "ui_volume" => { cfg.ui_volume = num.min(100); "language" }
                                "wallpaper" if text.is_empty() || text == "custom" || crate::theme::WALLPAPERS.iter().any(|w| w.0 == text) => { cfg.wallpaper = text; "" }
                                "wallpaper_dim" => { cfg.wallpaper_dim = num.min(80); "" }
                                "custom_css" => { cfg.custom_css = text.chars().take(100_000).collect(); "refresh" }
                                _ => return respond(400, "text/plain", b"reglage inconnu".to_vec()),
                            };
                            st.save_settings();
                            drop(st);
                            if !reload.is_empty() {
                                let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("{reload}:0")));
                            }
                        }
                        "set-wallpaper" => {
                            // Image envoyée par la page (data: URL).
                            let data = s("data");
                            let Some(b64) = data.split_once(";base64,").map(|x| x.1) else {
                                return respond(400, "text/plain", b"image invalide".to_vec());
                            };
                            use base64::Engine as _;
                            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) else {
                                return respond(400, "text/plain", b"image invalide".to_vec());
                            };
                            if bytes.len() > 25 << 20 || image_mime(&bytes).is_none() {
                                return respond(400, "text/plain", b"image trop grosse ou format inconnu".to_vec());
                            }
                            let _ = std::fs::write(crate::data_dir().join("profil").join("wallpaper.img"), &bytes);
                            st.settings.wallpaper = "custom".into();
                            st.settings.wallpaper_ver = crate::store::now();
                            st.save_settings();
                        }
                        "set-tracking" | "set-doh" | "set-scheme" => {
                            let v = s("value");
                            match s("cmd").as_str() {
                                "set-tracking" if ["strict", "balanced", "basic", "off"].contains(&v.as_str()) => st.settings.tracking = v,
                                "set-scheme" if ["auto", "light", "dark"].contains(&v.as_str()) => st.settings.color_scheme = v,
                                "set-doh" if crate::DOH.iter().any(|d| d.0 == v) => st.settings.doh = v,
                                _ => return respond(400, "text/plain", b"valeur inconnue".to_vec()),
                            }
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("profile:0".into()));
                        }
                        "perm-remove" => {
                            st.set_perm(&s("origin"), &s("kind"), None);
                        }
                        "privacy-reset" => st.reset_privacy(),
                        "reading-read" => st.set_read(&s("url"), a.get("read").and_then(|v| v.as_bool()).unwrap_or(true)),
                        "reading-remove" => st.remove_reading(&s("url")),
                        "notes-save" => {
                            let text = s("text");
                            if text.len() > 1_000_000 {
                                return respond(400, "text/plain", b"trop long".to_vec());
                            }
                            st.notes = crate::store::Notes { text, time: crate::store::now() };
                            st.save_notes();
                        }
                        "reading-clear-read" => st.clear_read(),
                        "tor-country" => {
                            let cc = s("value");
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("torcountry:{cc}")));
                        }
                        "profile-create" => {
                            let p = crate::profiles::create(&crate::base_dir(), &s("name"), &s("color"));
                            if a.get("open").and_then(|v| v.as_bool()) == Some(true) {
                                let _ = crate::profiles::open(&p.id);
                            }
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("profilechanged:0".into()));
                        }
                        "profile-update" => {
                            let (name, color) = (s("name"), s("color"));
                            crate::profiles::update(&crate::base_dir(), &s("id"), (!name.is_empty()).then_some(name.as_str()), (!color.is_empty()).then_some(color.as_str()));
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("profilechanged:0".into()));
                        }
                        "profile-delete" => {
                            if let Err(e) = crate::profiles::delete(&crate::base_dir(), &s("id")) {
                                return respond(400, "text/plain", e.into_bytes());
                            }
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("profilechanged:0".into()));
                        }
                        "profile-open" => {
                            if let Err(e) = crate::profiles::open(&s("id")) {
                                return respond(500, "text/plain", e.into_bytes());
                            }
                        }
                        // « Continuer quand même » sur la page d'avertissement d'un site dangereux.
                        "danger-allow" => {
                            crate::threats::allow(&s("url"));
                        }
                        "video-url" => {
                            let url = s("url");
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("videourl:{url}")));
                        }
                        "reading-open" => {
                            let url = s("url");
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("readingopen:{url}")));
                        }
                        "ext-install" => {
                            let Some(id) = crate::extensions::parse_id(&s("value")) else {
                                return respond(400, "text/plain", b"identifiant introuvable".to_vec());
                            };
                            st.ext_status = format!("download:{id}");
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("extinstall:{id}")));
                        }
                        cmd @ ("ext-enable" | "ext-remove" | "ext-open") => {
                            let id = s("id");
                            if crate::extensions::parse_id(&id).as_deref() != Some(id.as_str()) {
                                return respond(400, "text/plain", b"identifiant invalide".to_vec());
                            }
                            let action = match cmd {
                                "ext-enable" => format!("extenable:{id},{}", if a.get("on").and_then(|v| v.as_bool()) == Some(true) { 1 } else { 0 }),
                                "ext-remove" => format!("extremove:{id}"),
                                _ => format!("extopen:{id},{}", if s("which") == "options" { "options" } else { "popup" }),
                            };
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(action));
                        }
                        cmd @ ("tasks-refresh" | "task-close" | "task-discard") => {
                            let action = match cmd {
                                "tasks-refresh" => "tasks:0".to_string(),
                                "task-close" => format!("taskclose:{}", n("tab")),
                                _ => format!("taskdiscard:{}", n("tab")),
                            };
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(action));
                        }
                        "set-shortcut" => {
                            let (action, combo) = (s("action"), s("combo").to_lowercase());
                            let valid = crate::SHORTCUTS.iter().any(|x| x.0 == action)
                                && !combo.is_empty() && combo.len() < 40
                                && combo.split('+').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || "-=[];',./\\`".contains(c) || !c.is_ascii()));
                            if !valid {
                                return respond(400, "text/plain", b"raccourci invalide".to_vec());
                            }
                            st.settings.shortcuts.retain(|_, a| *a != action);
                            st.settings.shortcuts.insert(combo, action);
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("keys:0".into()));
                        }
                        "remove-shortcut" => {
                            let action = s("action");
                            st.settings.shortcuts.retain(|_, a| *a != action);
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("keys:0".into()));
                        }
                        "sync-enable" => {
                            let (dir, pass) = (s("dir").trim().to_string(), s("pass"));
                            if dir.is_empty() || pass.chars().count() < 8 {
                                return respond(400, "text/plain", b"dossier ou phrase secrete manquant".to_vec());
                            }
                            if !crate::sync::save_pass(&crate::data_dir().join("profil"), &pass) {
                                return respond(500, "text/plain", b"phrase secrete non enregistree".to_vec());
                            }
                            st.settings.sync_dir = dir;
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("syncfirst:0".into()));
                        }
                        "sync-now" => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("sync:0".into()));
                        }
                        "sync-disable" => {
                            st.settings.sync_dir.clear();
                            st.sync_status.clear();
                            st.save_settings();
                            crate::sync::forget_pass(&crate::data_dir().join("profil"));
                        }
                        "set-filter-list" => {
                            let id = s("id");
                            if !crate::filters::LISTS.iter().any(|l| l.0 == id) {
                                return respond(400, "text/plain", b"liste inconnue".to_vec());
                            }
                            st.settings.filter_lists.retain(|l| *l != id);
                            if a.get("on").and_then(|v| v.as_bool()) == Some(true) {
                                st.settings.filter_lists.push(id);
                            }
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("filters:0".into()));
                        }
                        "set-user-filters" => {
                            let v = s("value");
                            if v.len() > 500_000 {
                                return respond(400, "text/plain", b"trop long".to_vec());
                            }
                            st.settings.user_filters = v.replace("\r\n", "\n");
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("filters:0".into()));
                        }
                        "filters-update" => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("filters:1".into()));
                        }
                        "set-choice" => {
                            let (key, v) = (s("key"), s("value"));
                            let ok = match key.as_str() {
                                "autoplay" => ["allow", "mute", "block"].contains(&v.as_str()),
                                "screen_filter" => ["", "warm", "gray", "contrast"].contains(&v.as_str()),
                                "archive_hours" => ["0", "12", "24", "72", "168"].contains(&v.as_str()),
                                _ => false,
                            };
                            if !ok {
                                return respond(400, "text/plain", b"valeur inconnue".to_vec());
                            }
                            match key.as_str() {
                                "autoplay" => st.settings.autoplay = v,
                                "screen_filter" => st.settings.screen_filter = v,
                                _ => st.settings.archive_hours = v.parse().unwrap_or(0),
                            }
                            st.save_settings();
                            drop(st);
                            let action = if key == "autoplay" { "keys:0" } else { "refresh:0" };
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(action.into()));
                        }
                        "set-discard" => {
                            st.settings.discard_minutes = n("value").min(1440) as u32;
                            st.save_settings();
                        }
                        "set-sleep" => {
                            st.settings.sleep_minutes = n("value").min(240) as u32;
                            st.save_settings();
                        }
                        "set-bool" => {
                            let v = a.get("value").and_then(|v| v.as_bool()).unwrap_or(true);
                            let key = s("key");
                            match key.as_str() {
                                "eco" => st.settings.eco = v,
                                "dl_accel" => st.settings.dl_accel = v,
                                "restore_session" => st.settings.restore_session = v,
                                "suggest" => st.settings.suggest = v,
                                "bookmarks_bar" => st.settings.bookmarks_bar = v,
                                "newtab_tiles" => st.settings.newtab_tiles = v,
                                "bar_icons_only" => st.settings.bar_icons_only = v,
                                "video_popout" => st.settings.video_popout = v,
                                "fingerprint" => st.settings.fingerprint = v,
                                "mouse_gestures" => st.settings.gestures = v,
                                "auto_update" => st.settings.auto_update = v,
                                "cookie_autodelete" => st.settings.cookie_autodelete = v,
                                "vertical_tabs" => st.settings.vertical_tabs = v,
                                "block_third_party_cookies" => st.settings.block_third_party_cookies = v,
                                "https_only" => st.settings.https_only = v,
                                "threats" => st.settings.threats = v,
                                "clipboard_guard" => st.settings.clipboard_guard = v,
                                "smartscreen" => st.settings.smartscreen = v,
                                "webrtc_protect" => st.settings.webrtc_protect = v,
                                "cookie_banners" => st.settings.cookie_banners = v,
                                "gpc" => st.settings.gpc = v,
                                "clear_on_exit" => st.settings.clear_on_exit = v,
                                "force_dark" => st.settings.force_dark = v,
                                "pdf_viewer" => st.settings.pdf_viewer = v,
                                "side_panel" | "panel_bar" => st.settings.panel_bar = v,
                                "adblock" => st.settings.adblock = v,
                                "passwords" => st.settings.passwords = v,
                                "autofill" => st.settings.autofill = v,
                                "clean_links" => st.settings.clean_links = v,
                                "battery_saver" => st.settings.battery_saver = v,
                                "history_fts" => {
                                    st.settings.history_fts = v;
                                    if !v {
                                        crate::fts::clear();
                                    }
                                }
                                "sync_more" => st.settings.sync_more = v,
                                _ => return respond(400, "text/plain", b"option inconnue".to_vec()),
                            }
                            st.save_settings();
                            drop(st);
                            let action = if key == "passwords" || key == "autofill" { "autofill:0" } else if key == "mouse_gestures" || key == "video_popout" { "keys:0" } else { "refresh:0" };
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(action.into()));
                            if key == "adblock" || key == "threats" {
                                let _ = proxy.lock().unwrap().send_event(UserEvent::Action("filters:0".into()));
                            }
                        }
                        "allow-remove" => {
                            let host = s("value");
                            st.settings.adblock_allow.retain(|h| *h != host);
                            st.save_settings();
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("refresh:0".into()));
                        }
                        cmd @ ("clear-passwords" | "clear-autofill") => {
                            drop(st);
                            let a = if cmd == "clear-passwords" { "clearpw:0" } else { "clearaf:0" };
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(a.into()));
                        }
                        "clear-data" => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action("cleardata:0".into()));
                        }
                        cmd @ ("open" | "show" | "cancel" | "retry" | "pause" | "resume" | "restart") => {
                            drop(st);
                            let _ = proxy.lock().unwrap().send_event(UserEvent::Action(format!("{cmd}:{}", n("id"))));
                        }
                        _ => return respond(400, "text/plain", b"commande inconnue".to_vec()),
                    }
                    json_resp(json!({ "ok": true }))
                }
                _ => respond(404, "text/plain", b"introuvable".to_vec()),
            };
        }

        if path == "wallpaper" {
            let bytes = std::fs::read(crate::data_dir().join("profil").join("wallpaper.img")).unwrap_or_default();
            return match image_mime(&bytes) {
                Some(m) => respond(200, m, bytes),
                None => respond(404, "text/plain", b"aucune image".to_vec()),
            };
        }
        if path == "logo.png" {
            return respond(200, "image/png", include_bytes!("../assets/logo.png").to_vec());
        }
        // Les pages (qui contiennent le jeton) ne s'ouvrent que dans un onglet, jamais lues par un script.
        if header("sec-fetch-mode").is_some_and(|m| m != "navigate") {
            return respond(403, "text/plain", b"interdit".to_vec());
        }
        match PAGES.iter().find(|p| **p == path) {
            Some(page) if !full && !OPEN_PAGES.contains(page) => respond(403, "text/plain", b"interdit".to_vec()),
            Some(page) => {
                let nonce = crate::random_token();
                let head = crate::theme::head(&store.lock().unwrap().settings);
                let html = include_str!("internal.html")
                    .replace("{{I18N}}", &head)
                    .replace("{{PAGE}}", page)
                    .replace("{{TOKEN}}", &token)
                    .replace("{{NONCE}}", &nonce);
                with_policy(respond(200, "text/html; charset=utf-8", html.into_bytes()), &page_policy(&nonce))
            }
            None => respond(404, "text/html; charset=utf-8", b"<h1>Page introuvable</h1>".to_vec()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_protegees() {
        for p in ["passwords", "settings", "history", "extensions", "profiles", "welcome", "notes"] {
            assert!(guarded(&internal_url(p)) && guarded(&format!("{}?x#y", internal_url(p))), "{p}");
        }
        for u in [internal_url("newtab"), internal_url("danger"), pdf_url("pdfjs/web/viewer.html"), "https://exemple.fr/passwords".into(), internal_url("inconnue")] {
            assert!(!guarded(&u), "{u}");
        }
        for u in ["http://lynxi.localhost/x", "http://LYNXI.localhost:80/", "https://lynxi.localhost", "lynxi://localhost/settings", "Lynxi://x", "http://a@lynxipdf.localhost/pdfjs/", "http://rustfox.localhost/settings"] {
            assert!(own_address(u), "{u}");
        }
        for u in ["https://lynxi.fr/", "http://lynxi.localhost.pirate.fr/", "https://a.fr/?u=http://lynxi.localhost/", ""] {
            assert!(!own_address(u), "{u}");
        }
    }

    #[test]
    fn demandes_vers_une_autre_adresse() {
        let ok = |u: &str| addressed_to_us(&Request::builder().uri(u).body(Vec::new()).unwrap());
        assert!(ok("lynxi://localhost/passwords"));
        // Ce que devient « http://lynxi.pirate.com/passwords » une fois passé par le moteur.
        assert!(!ok("lynxi://pirate.com/passwords") && !ok("lynxi://localhost.pirate.com/passwords") && !ok("lynxi://localhost:8080/passwords") && !ok("lynxi://a@localhost/passwords"));
    }

    #[test]
    fn scripts_des_pages() {
        // Tous les scripts portent le numéro de la page, et aucun n'est écrit dans un attribut (il serait refusé).
        let html = include_str!("internal.html");
        assert_eq!(html.matches("<script").count(), html.matches("<script nonce=\"{{NONCE}}\">").count());
        assert!(!["onclick=\"", "onerror=\"", "onload=\"", "onchange=\"", "oninput=\""].iter().any(|h| html.contains(h)));
        assert!(page_policy("abc").contains("script-src 'nonce-abc';"));
        let r = with_policy(respond(200, "text/html", Vec::new()), &page_policy("abc"));
        assert_eq!(r.headers().get_all("Content-Security-Policy").iter().count(), 1);
    }

    #[test]
    fn decodage_adresse() {
        assert_eq!(percent_decode("a%20b+c"), "a b c");
        assert_eq!(percent_decode("fin%41"), "finA");
        // Un « % » suivi d'un caractère accentué ne doit pas faire planter.
        assert_eq!(percent_decode("x%é"), "x%é");
        assert_eq!(percent_decode("%e9t%C3%A9"), "\u{fffd}té");
        assert_eq!(percent_decode("100%"), "100%");
    }
}
