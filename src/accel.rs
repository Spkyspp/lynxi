// Téléchargements accélérés : un fichier est découpé en morceaux téléchargés en même temps
// par plusieurs connexions, avec pause, reprise (même après avoir fermé Lynxi) et limite de vitesse.
//
// Idées reprises de Prism Download Manager (https://github.com/FortoGraphy/prism-download-manager,
// licence MIT, © 2026 Jan Sechovec et les contributeurs de Prism), réécrites pour Lynxi :
// - découpage dynamique : une connexion qui a fini aide la plus lente en coupant son morceau en deux,
//   pour que toutes les connexions restent occupées jusqu'au dernier octet ;
// - écriture directe à la bonne place dans un fichier « .lynxidl », renommé à la fin ;
// - reprise vérifiée : le fichier ne doit pas avoir changé sur le serveur (ETag / Last-Modified / taille) ;
// - un serveur qui refuse les connexions en plus (429, 503) garde moins de connexions au lieu d'échouer.
//
// Les onglets privés et « autre pays » (Tor) n'utilisent jamais ce module : leurs téléchargements
// restent dans WebView2 (qui passe par Tor pour les onglets « autre pays »).
#![cfg_attr(not(windows), allow(dead_code))]

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Fichier en cours d'écriture, à côté du fichier final.
pub const PART_EXT: &str = ".lynxidl";
/// État de reprise, à côté du fichier en cours.
const STATE_EXT: &str = ".lynxidl.json";
/// En dessous de cette taille, une seule connexion suffit : WebView2 s'en charge.
pub const MIN_SIZE: u64 = 4 << 20;
/// Un morceau n'est coupé en deux que s'il reste au moins deux fois cette taille.
const MIN_SPLIT: u64 = 1 << 20;
/// Essais sans aucun progrès avant d'abandonner une connexion.
const MAX_RETRIES: u32 = 6;

const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seg {
    pub start: u64,
    pub pos: u64,
    pub end: u64,
    #[serde(skip)]
    owner: Option<usize>,
}

impl Seg {
    fn new(start: u64, end: u64) -> Self {
        Seg { start, pos: start, end, owner: None }
    }
    fn left(&self) -> u64 {
        self.end.saturating_sub(self.pos)
    }
}

/// Ce qu'il faut pour reprendre un téléchargement (écrit à côté du fichier en cours).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Resume {
    pub url: String,
    pub total: u64,
    pub etag: String,
    pub last_modified: String,
    pub segs: Vec<Seg>,
    #[serde(default)]
    pub referrer: String,
    #[serde(default)]
    pub user_agent: String,
}

/// Résultat de la première requête : le serveur accepte les morceaux et donne la taille.
#[derive(Clone, Debug)]
pub struct Probe {
    /// Adresse finale (après redirections).
    pub url: String,
    pub total: u64,
    pub etag: String,
    pub last_modified: String,
    /// Les cookies du site d'origine peuvent être envoyés à l'adresse finale (même site).
    pub same_host: bool,
}

#[derive(Clone)]
pub struct Request {
    pub id: u32,
    /// Fichier final choisi par le navigateur.
    pub path: String,
    /// Page d'où vient le téléchargement (Referer, Zone.Identifier).
    pub referrer: String,
    pub user_agent: String,
    /// En-tête Cookie (vide si aucun, ou si l'adresse finale est sur un autre site).
    pub cookies: String,
    pub connections: usize,
    pub probe: Probe,
    /// Taille maximale d'une requête (0 = sans limite). YouTube ralentit les requêtes trop grandes :
    /// chaque connexion y demande des morceaux de 10 Mo l'un après l'autre.
    pub max_chunk: u64,
}

pub enum Update {
    /// `parts` : état de chaque morceau (début, position, fin) pour la barre segmentée.
    Progress { received: u64, total: u64, speed: u64, connections: u32, parts: Vec<(u64, u64, u64)> },
    Done(String),
    Paused,
    Canceled,
    Failed(String),
}

pub type Notify = Arc<dyn Fn(u32, Update) + Send + Sync>;

struct Job {
    ctl: Arc<AtomicU8>,
}

static JOBS: Mutex<Option<HashMap<u32, Job>>> = Mutex::new(None);
/// Téléchargements en pause pendant cette session : on garde les cookies pour reprendre.
static PAUSED: Mutex<Option<HashMap<u32, Request>>> = Mutex::new(None);
/// Limite de vitesse globale en octets par seconde (0 = sans limite).
static LIMIT: AtomicU64 = AtomicU64::new(0);
static BUCKET: Mutex<Option<(Instant, u64)>> = Mutex::new(None);

pub fn set_limit(bytes_per_sec: u64) {
    LIMIT.store(bytes_per_sec, Ordering::Relaxed);
}

/// Attend si la limite de vitesse globale est dépassée (fenêtres de 100 ms, partagées par toutes les connexions).
fn throttle(n: u64) {
    loop {
        let limit = LIMIT.load(Ordering::Relaxed);
        if limit == 0 {
            return;
        }
        let per_window = (limit / 10).max(1);
        let wait = {
            let mut b = BUCKET.lock().unwrap();
            let now = Instant::now();
            let (start, used) = b.get_or_insert((now, 0));
            if now.duration_since(*start) >= Duration::from_millis(100) {
                *start = now;
                *used = 0;
            }
            if *used < per_window {
                *used += n;
                return;
            }
            Duration::from_millis(100).saturating_sub(now.duration_since(*start))
        };
        std::thread::sleep(wait.max(Duration::from_millis(5)));
    }
}

pub fn part_path(path: &str) -> String {
    format!("{path}{PART_EXT}")
}
fn state_path(path: &str) -> String {
    format!("{path}{STATE_EXT}")
}

/// Un téléchargement interrompu peut reprendre là où il s'était arrêté.
pub fn has_resume(path: &str) -> bool {
    load_resume(path).is_some() && Path::new(&part_path(path)).exists()
}

pub fn load_resume(path: &str) -> Option<Resume> {
    let r: Resume = serde_json::from_str(&std::fs::read_to_string(state_path(path)).ok()?).ok()?;
    let ok = r.total > 0 && !r.segs.is_empty() && r.segs.iter().all(|s| s.start <= s.pos && s.pos <= s.end && s.end <= r.total);
    ok.then_some(r)
}

/// Efface le fichier en cours et son état (téléchargement annulé).
pub fn discard(path: &str) {
    let _ = std::fs::remove_file(part_path(path));
    let _ = std::fs::remove_file(state_path(path));
}

pub fn is_running(id: u32) -> bool {
    JOBS.lock().unwrap().as_ref().map(|j| j.contains_key(&id)).unwrap_or(false)
}

fn signal(id: u32, v: u8) -> bool {
    match JOBS.lock().unwrap().as_ref().and_then(|j| j.get(&id)) {
        Some(job) => {
            job.ctl.store(v, Ordering::Relaxed);
            true
        }
        None => false,
    }
}

pub fn pause(id: u32) -> bool {
    signal(id, PAUSE)
}

pub fn cancel(id: u32) -> bool {
    signal(id, CANCEL)
}

/// Fermeture de Lynxi : tout est mis en pause pour reprendre au prochain démarrage.
pub fn pause_all() {
    let ids: Vec<u32> = JOBS.lock().unwrap().as_ref().map(|j| j.keys().copied().collect()).unwrap_or_default();
    for id in &ids {
        pause(*id);
    }
    let deadline = Instant::now() + Duration::from_millis(1500);
    while !ids.is_empty() && Instant::now() < deadline && JOBS.lock().unwrap().as_ref().map(|j| !j.is_empty()).unwrap_or(false) {
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Reprise après un redémarrage de Lynxi : les cookies ne sont jamais écrits sur le disque,
/// on reprend sans eux (le serveur vérifie ; en cas de refus, « Recommencer » relance la page).
pub fn request_from_disk(id: u32, path: &str, connections: usize) -> Option<Request> {
    let r = load_resume(path)?;
    Some(Request {
        id,
        path: path.to_string(),
        // Fichiers d'état des anciennes versions : l'adresse complète de la page y était écrite.
        referrer: referer_for(&r.referrer, &r.url),
        user_agent: if r.user_agent.is_empty() { "Mozilla/5.0 (Windows NT 10.0; Win64; x64)".into() } else { r.user_agent },
        cookies: String::new(),
        connections,
        probe: Probe { url: r.url, total: r.total, etag: r.etag, last_modified: r.last_modified, same_host: false },
        max_chunk: 0,
    })
}

/// Requête en pause pendant cette session (avec ses cookies).
pub fn take_paused(id: u32) -> Option<Request> {
    PAUSED.lock().unwrap().as_mut().and_then(|p| p.remove(&id))
}

/// `timeout` : durée maximale d'une requête. Pour les morceaux, une connexion bloquée est
/// ainsi relancée là où elle en était.
fn agent(user_agent: &str, timeout: u64) -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(user_agent);
    #[cfg(windows)]
    let cfg = cfg.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    #[cfg(test)]
    let cfg = cfg.proxy(None);
    cfg.build().new_agent()
}

fn header(resp: &ureq::http::Response<ureq::Body>, name: &str) -> String {
    resp.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").trim().to_string()
}

/// « bytes 0-0/12345 » → (0, 0, 12345)
fn content_range(v: &str) -> Option<(u64, u64, u64)> {
    let v = v.trim().strip_prefix("bytes")?.trim();
    let (range, total) = v.split_once('/')?;
    let (a, b) = range.split_once('-')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?, total.trim().parse().ok()?))
}

fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    host.to_ascii_lowercase()
}

/// « https://exemple.fr:8443 » : schéma et hôte (avec port), en minuscules.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let host = host_of(url);
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

/// Même origine (schéma, hôte et port identiques).
pub fn same_origin(a: &str, b: &str) -> bool {
    matches!((origin_of(a), origin_of(b)), (Some(x), Some(y)) if x == y)
}

/// En-tête Referer qu'enverrait le navigateur (règle « strict-origin-when-cross-origin ») :
/// l'adresse complète pour la même origine, seulement l'origine pour un autre site, et rien
/// du tout de https vers http (ni identifiants, ni fragment).
pub fn referer_for(page: &str, target: &str) -> String {
    let (Some(from), Some(to)) = (origin_of(page), origin_of(target)) else { return String::new() };
    if from.starts_with("https://") && to.starts_with("http://") {
        return String::new();
    }
    if from != to {
        return format!("{from}/");
    }
    // Même origine : adresse sans fragment ni identifiants (« user:pass@ »).
    let page = page.split('#').next().unwrap_or(page);
    let rest = &page[page.find("://").map(|i| i + 3).unwrap_or(0)..];
    let path = rest.find(['/', '?']).map(|i| &rest[i..]).unwrap_or("/");
    let path = if path.starts_with('?') { format!("/{path}") } else { path.to_string() };
    format!("{from}{path}").replace(['\r', '\n'], "")
}

/// Adresse d'une redirection (relative ou absolue).
pub fn join(base: &str, loc: &str) -> Option<String> {
    if loc.starts_with("https://") || loc.starts_with("http://") {
        return Some(loc.to_string());
    }
    let (scheme, rest) = base.split_once("://")?;
    if let Some(l) = loc.strip_prefix("//") {
        return Some(format!("{scheme}://{l}"));
    }
    let host = rest.split(['/', '?', '#']).next()?;
    if loc.starts_with('/') {
        return Some(format!("{scheme}://{host}{loc}"));
    }
    let path = &rest[host.len()..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let dir = path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    Some(format!("{scheme}://{host}{dir}/{loc}"))
}

/// Vérifie que le serveur accepte les téléchargements par morceaux et que le fichier a bien
/// la taille attendue. Les cookies ne sont envoyés qu'au site d'origine (jamais à un autre site
/// vers lequel on est redirigé), et une redirection de https vers http est refusée.
/// `page` : adresse de la page d'origine, réduite pour chaque requête par `referer_for`.
pub fn probe(url: &str, cookies: &str, page: &str, user_agent: &str, expected: u64) -> Result<Probe, String> {
    // Vérification rapide : le téléchargement attend la réponse.
    let agent = agent(user_agent, 15);
    let origin = host_of(url);
    let mut cur = url.to_string();
    for _ in 0..10 {
        if !cur.starts_with("https://") && !cur.starts_with("http://") {
            return Err("adresse non prise en charge".into());
        }
        let same = host_of(&cur) == origin;
        let mut req = agent.get(&cur).header("Range", "bytes=0-0").header("Accept-Encoding", "identity");
        if same && !cookies.is_empty() {
            req = req.header("Cookie", cookies);
        }
        let referrer = referer_for(page, &cur);
        if !referrer.is_empty() {
            req = req.header("Referer", &referrer);
        }
        let resp = req.call().map_err(|e| e.to_string())?;
        let status = resp.status().as_u16();
        if (300..400).contains(&status) {
            let next = join(&cur, &header(&resp, "location")).ok_or("redirection invalide")?;
            if cur.starts_with("https://") && next.starts_with("http://") {
                return Err("redirection vers une adresse non sécurisée".into());
            }
            cur = next;
            continue;
        }
        if status != 206 {
            return Err(format!("le serveur ne découpe pas le fichier (HTTP {status})"));
        }
        let (a, _, total) = content_range(&header(&resp, "content-range")).ok_or("taille inconnue")?;
        if a != 0 || total == 0 || (expected > 0 && total != expected) {
            return Err("taille différente de celle du navigateur".into());
        }
        if !header(&resp, "content-encoding").is_empty() && header(&resp, "content-encoding") != "identity" {
            return Err("fichier compressé par le serveur".into());
        }
        return Ok(Probe {
            url: cur.clone(),
            total,
            etag: header(&resp, "etag"),
            last_modified: header(&resp, "last-modified"),
            same_host: same,
        });
    }
    Err("trop de redirections".into())
}

/// Découpe initiale en `n` morceaux à peu près égaux (alignés sur 4 Kio).
fn split(total: u64, n: usize) -> Vec<Seg> {
    let n = (n.max(1) as u64).min((total / MIN_SPLIT).max(1));
    let size = (total / n) & !4095;
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..n {
        let end = if i == n - 1 || size == 0 { total } else { start + size };
        out.push(Seg::new(start, end));
        start = end;
        if start >= total {
            break;
        }
    }
    out
}

/// Prochain morceau pour la connexion `me` : un morceau libre, sinon la moitié de celui qui
/// a le plus de travail restant.
fn take(segs: &mut Vec<Seg>, me: usize) -> Option<usize> {
    if let Some(i) = segs.iter().position(|s| s.owner.is_none() && s.left() > 0) {
        segs[i].owner = Some(me);
        return Some(i);
    }
    let (i, left) = segs.iter().enumerate().filter(|(_, s)| s.owner.is_some()).map(|(i, s)| (i, s.left())).max_by_key(|x| x.1)?;
    if left < 2 * MIN_SPLIT {
        return None;
    }
    let s = &mut segs[i];
    let mid = (s.pos + left / 2) & !4095;
    let mid = mid.max(s.pos + MIN_SPLIT);
    let mut n = Seg::new(mid, s.end);
    s.end = mid;
    n.owner = Some(me);
    segs.push(n);
    Some(segs.len() - 1)
}

struct Shared {
    req: Request,
    segs: Mutex<Vec<Seg>>,
    file: File,
    ctl: Arc<AtomicU8>,
    received: AtomicU64,
    active: AtomicU64,
    error: Mutex<String>,
}

#[cfg(windows)]
fn write_at(f: &File, mut off: u64, mut buf: &[u8]) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = f.seek_write(buf, off)?;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}

#[cfg(unix)]
fn write_at(f: &File, off: u64, buf: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    f.write_all_at(buf, off)
}

/// Fichier « creux » sous Windows : écrire loin dans le fichier ne force pas NTFS à remplir
/// de zéros tout ce qui précède (sinon gros ralentissement au début des gros fichiers).
#[cfg(windows)]
fn make_sparse(f: &File) {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Ioctl::FSCTL_SET_SPARSE;
    use windows::Win32::System::IO::DeviceIoControl;
    let mut ret = 0u32;
    unsafe {
        let _ = DeviceIoControl(HANDLE(f.as_raw_handle() as _), FSCTL_SET_SPARSE, None, 0, None, 0, Some(&mut ret), None);
    }
}
#[cfg(not(windows))]
fn make_sparse(_: &File) {}

enum Outcome {
    /// Morceau terminé (ou repris par une autre connexion).
    Done,
    /// Requête terminée (taille limitée), le morceau continue avec une nouvelle requête.
    More,
    /// Le serveur refuse cette connexion en plus : on en garde moins.
    Refused,
    /// Erreur passagère (réseau) : on peut réessayer.
    Retry(String),
    /// Erreur définitive (le fichier a changé, plus de place…).
    Fatal(String),
    Stopped,
}

fn fetch(sh: &Shared, agent: &ureq::Agent, me: usize, idx: usize) -> Outcome {
    let (pos, end) = {
        let segs = sh.segs.lock().unwrap();
        (segs[idx].pos, segs[idx].end)
    };
    if pos >= end {
        return Outcome::Done;
    }
    let p = &sh.req.probe;
    // Fin de cette requête : la fin du morceau, ou plus tôt si les requêtes sont limitées en taille.
    let req_end = if sh.req.max_chunk > 0 { end.min(pos + sh.req.max_chunk) } else { end };
    let mut req = agent
        .get(&p.url)
        .header("Range", &format!("bytes={pos}-{}", req_end - 1))
        .header("Accept-Encoding", "identity");
    if !sh.req.cookies.is_empty() {
        req = req.header("Cookie", &sh.req.cookies);
    }
    let referrer = referer_for(&sh.req.referrer, &p.url);
    if !referrer.is_empty() {
        req = req.header("Referer", &referrer);
    }
    // Le serveur renvoie le fichier entier (200) au lieu du morceau si le fichier a changé.
    if !p.etag.is_empty() && !p.etag.starts_with("W/") {
        req = req.header("If-Range", &p.etag);
    } else if !p.last_modified.is_empty() {
        req = req.header("If-Range", &p.last_modified);
    }
    let resp = match req.call() {
        Ok(r) => r,
        Err(e) => return Outcome::Retry(e.to_string()),
    };
    let status = resp.status().as_u16();
    match status {
        206 => {}
        429 | 503 if me != 0 => return Outcome::Refused,
        408 | 429 | 500 | 502 | 503 | 504 => return Outcome::Retry(format!("HTTP {status}")),
        403 if me != 0 => return Outcome::Refused,
        200 => return Outcome::Fatal("le fichier a changé sur le serveur".into()),
        _ => return Outcome::Fatal(format!("HTTP {status}")),
    }
    match content_range(&header(&resp, "content-range")) {
        Some((a, _, t)) if a == pos && t == p.total => {}
        _ => return Outcome::Fatal("le fichier a changé sur le serveur".into()),
    }
    let mut body = resp.into_body().into_reader();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        if sh.ctl.load(Ordering::Relaxed) != RUN {
            return Outcome::Stopped;
        }
        let n = match body.read(&mut buf) {
            Ok(0) => {
                // Fin de la réponse : morceau terminé, ou connexion coupée trop tôt.
                let segs = sh.segs.lock().unwrap();
                return if segs[idx].pos >= segs[idx].end {
                    Outcome::Done
                } else if segs[idx].pos >= req_end {
                    Outcome::More
                } else {
                    Outcome::Retry("connexion coupée".into())
                };
            }
            Ok(n) => n as u64,
            Err(e) => return Outcome::Retry(e.to_string()),
        };
        // La fin du morceau a pu être avancée par une autre connexion qui en a pris la moitié.
        let (pos, end) = {
            let segs = sh.segs.lock().unwrap();
            (segs[idx].pos, segs[idx].end)
        };
        let take = n.min(end.saturating_sub(pos));
        if take > 0 {
            if let Err(e) = write_at(&sh.file, pos, &buf[..take as usize]) {
                return Outcome::Fatal(format!("écriture impossible : {e}"));
            }
            sh.segs.lock().unwrap()[idx].pos = pos + take;
            sh.received.fetch_add(take, Ordering::Relaxed);
            throttle(take);
        }
        if pos + take >= end {
            return Outcome::Done;
        }
        if pos + take >= req_end {
            return Outcome::More;
        }
    }
}

fn worker(sh: Arc<Shared>, me: usize) {
    let agent = agent(&sh.req.user_agent, 120);
    let release = |idx: usize| {
        let mut segs = sh.segs.lock().unwrap();
        if segs[idx].owner == Some(me) {
            segs[idx].owner = None;
        }
    };
    loop {
        if sh.ctl.load(Ordering::Relaxed) != RUN {
            return;
        }
        let Some(idx) = take(&mut sh.segs.lock().unwrap(), me) else { return };
        sh.active.fetch_add(1, Ordering::Relaxed);
        let mut tries = 0;
        let result = loop {
            let before = sh.segs.lock().unwrap()[idx].pos;
            match fetch(&sh, &agent, me, idx) {
                Outcome::Retry(e) => {
                    let after = sh.segs.lock().unwrap()[idx].pos;
                    tries = if after > before { 1 } else { tries + 1 };
                    if tries > MAX_RETRIES {
                        break Err(e);
                    }
                    // Attente croissante (0,5 s, 1 s, 2 s… jusqu'à 30 s), interrompue par la pause.
                    let wait = Duration::from_millis((500u64 << (tries - 1).min(6)).min(30_000));
                    let until = Instant::now() + wait;
                    while Instant::now() < until && sh.ctl.load(Ordering::Relaxed) == RUN {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
                Outcome::Done => break Ok(true),
                Outcome::More => tries = 0,
                Outcome::Stopped => break Ok(false),
                Outcome::Refused => break Ok(false),
                Outcome::Fatal(e) => {
                    *sh.error.lock().unwrap() = e;
                    sh.ctl.compare_exchange(RUN, PAUSE, Ordering::Relaxed, Ordering::Relaxed).ok();
                    break Ok(false);
                }
            }
        };
        sh.active.fetch_sub(1, Ordering::Relaxed);
        release(idx);
        match result {
            Ok(true) => continue,
            Ok(false) => return,
            Err(e) => {
                let mut err = sh.error.lock().unwrap();
                if err.is_empty() {
                    *err = e;
                }
                return;
            }
        }
    }
}

fn save_state(sh: &Shared) {
    let segs = sh.segs.lock().unwrap().clone();
    // Les octets doivent être sur le disque avant que l'état dise qu'ils y sont.
    let _ = sh.file.sync_data();
    let r = Resume {
        url: sh.req.probe.url.clone(),
        total: sh.req.probe.total,
        etag: sh.req.probe.etag.clone(),
        last_modified: sh.req.probe.last_modified.clone(),
        segs,
        referrer: sh.req.referrer.clone(),
        user_agent: sh.req.user_agent.clone(),
    };
    if let Ok(s) = serde_json::to_string(&r) {
        let p = state_path(&sh.req.path);
        let tmp = format!("{p}.tmp");
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        }
    }
}

/// Nom libre : « fichier.zip », sinon « fichier (1).zip »…
fn free_name(path: &str) -> String {
    if !Path::new(path).exists() {
        return path.to_string();
    }
    let p = PathBuf::from(path);
    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for i in 1..1000 {
        let c = dir.join(format!("{stem} ({i}){ext}"));
        if !c.exists() {
            return c.display().to_string();
        }
    }
    path.to_string()
}

/// Marque « venant d'Internet » (Mark of the Web), comme le fait le navigateur : Windows et
/// Office se méfient alors du fichier (SmartScreen, mode protégé).
#[cfg(windows)]
pub fn mark_of_the_web(path: &str, referrer: &str, url: &str) {
    let clean = |u: &str| if u.starts_with("http") { u.replace(['\r', '\n'], "") } else { String::new() };
    let mut s = String::from("[ZoneTransfer]\r\nZoneId=3\r\n");
    let (r, h) = (clean(referrer), clean(url));
    if !r.is_empty() {
        s.push_str(&format!("ReferrerUrl={r}\r\n"));
    }
    if !h.is_empty() {
        s.push_str(&format!("HostUrl={h}\r\n"));
    }
    let _ = std::fs::write(format!("{path}:Zone.Identifier"), s);
}

/// Lance (ou reprend avec `resume`) un téléchargement accéléré dans un fil à part.
pub fn start(req: Request, resume: Option<Resume>, notify: Notify) {
    let id = req.id;
    let ctl = Arc::new(AtomicU8::new(RUN));
    {
        let mut jobs = JOBS.lock().unwrap();
        let jobs = jobs.get_or_insert_with(HashMap::new);
        if jobs.contains_key(&id) {
            return;
        }
        jobs.insert(id, Job { ctl: ctl.clone() });
    }
    std::thread::spawn(move || {
        let result = run(req.clone(), resume, ctl, &notify);
        JOBS.lock().unwrap().as_mut().map(|j| j.remove(&id));
        if matches!(result, Update::Paused) {
            PAUSED.lock().unwrap().get_or_insert_with(HashMap::new).insert(id, req);
        }
        notify(id, result);
    });
}

/// Télécharge dans le fil appelant (utilisé pour les flux des vidéos) ; `ctl` : 0 marche, 1 pause, 2 annulation.
pub fn run_blocking(req: Request, resume: Option<Resume>, ctl: Arc<AtomicU8>, notify: &Notify) -> Update {
    run(req, resume, ctl, notify)
}

fn run(req: Request, resume: Option<Resume>, ctl: Arc<AtomicU8>, notify: &Notify) -> Update {
    let total = req.probe.total;
    let part = part_path(&req.path);
    let segs = match resume {
        Some(r) if r.total == total && Path::new(&part).exists() => r.segs,
        _ => split(total, req.connections),
    };
    let fresh = segs.iter().all(|s| s.pos == s.start);
    let file = match OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&part) {
        Ok(f) => f,
        Err(e) => return Update::Failed(format!("fichier impossible à créer : {e}")),
    };
    if fresh {
        make_sparse(&file);
    }
    if file.metadata().map(|m| m.len()).unwrap_or(0) != total {
        if let Err(e) = file.set_len(total) {
            return Update::Failed(format!("pas assez de place : {e}"));
        }
    }
    let received = segs.iter().map(|s| s.pos - s.start).sum();
    let conns = req.connections.max(1);
    let sh = Arc::new(Shared {
        req,
        segs: Mutex::new(segs),
        file,
        ctl,
        received: AtomicU64::new(received),
        active: AtomicU64::new(0),
        error: Mutex::new(String::new()),
    });
    let spawn = |i: usize| {
        let sh = sh.clone();
        std::thread::spawn(move || worker(sh, i))
    };
    let mut workers: Vec<_> = (0..conns).map(spawn).collect();

    // Progression (4 fois par seconde), vitesse lissée, état de reprise toutes les 5 secondes.
    let id = sh.req.id;
    let (mut last_n, mut last_t, mut speed) = (received, Instant::now(), 0f64);
    let mut last_save = Instant::now();
    let mut last_chance = true;
    loop {
        if workers.iter().all(|w| w.is_finished()) {
            // Connexions en trop refusées par le serveur alors que la première avait déjà fini sa part : elle reprend le reste.
            let left = sh.segs.lock().unwrap().iter().any(|s| s.pos < s.end);
            let running = sh.ctl.load(Ordering::Relaxed) == RUN && sh.error.lock().unwrap().is_empty();
            if !(last_chance && left && running) {
                break;
            }
            last_chance = false;
            workers.push(spawn(0));
        }
        std::thread::sleep(Duration::from_millis(250));
        let n = sh.received.load(Ordering::Relaxed);
        let dt = last_t.elapsed().as_secs_f64().max(0.001);
        let inst = (n - last_n) as f64 / dt;
        speed = if speed == 0.0 { inst } else { speed * 0.7 + inst * 0.3 };
        (last_n, last_t) = (n, Instant::now());
        let active = sh.active.load(Ordering::Relaxed) as u32;
        let parts = sh.segs.lock().unwrap().iter().map(|s| (s.start, s.pos, s.end)).collect();
        notify(id, Update::Progress { received: n, total, speed: speed as u64, connections: active, parts });
        if last_save.elapsed() >= Duration::from_secs(5) {
            save_state(&sh);
            last_save = Instant::now();
        }
    }
    for w in workers {
        let _ = w.join();
    }

    let complete = sh.segs.lock().unwrap().iter().all(|s| s.pos >= s.end);
    let path = sh.req.path.clone();
    match sh.ctl.load(Ordering::Relaxed) {
        CANCEL => {
            drop(sh);
            discard(&path);
            return Update::Canceled;
        }
        _ if complete => {}
        PAUSE if sh.error.lock().unwrap().is_empty() => {
            save_state(&sh);
            return Update::Paused;
        }
        _ => {
            save_state(&sh);
            let e = sh.error.lock().unwrap().clone();
            return Update::Failed(if e.is_empty() { "le serveur ne répond plus".into() } else { e });
        }
    }
    if let Err(e) = sh.file.sync_all() {
        return Update::Failed(e.to_string());
    }
    let (referrer, url) = (sh.req.referrer.clone(), sh.req.probe.url.clone());
    drop(sh);
    let fin = free_name(&path);
    if let Err(e) = std::fs::rename(&part, &fin) {
        return Update::Failed(format!("impossible de renommer le fichier : {e}"));
    }
    let _ = std::fs::remove_file(state_path(&path));
    if let Err(e) = crate::threats::check_file(&fin, &referrer, &url) {
        return Update::Failed(e);
    }
    Update::Done(fin)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    #[test]
    fn decoupage() {
        let s = split(100 << 20, 8);
        assert_eq!(s.len(), 8);
        assert_eq!(s[0].start, 0);
        assert_eq!(s.last().unwrap().end, 100 << 20);
        for w in s.windows(2) {
            assert_eq!(w[0].end, w[1].start);
        }
        // Petit fichier : une seule connexion.
        assert_eq!(split(500_000, 8).len(), 1);
    }

    #[test]
    fn vol_de_travail() {
        let mut segs = vec![Seg::new(0, 10 << 20)];
        assert_eq!(take(&mut segs, 0), Some(0));
        // Plus de morceau libre : la deuxième connexion prend la moitié du premier.
        assert_eq!(take(&mut segs, 1), Some(1));
        assert_eq!(segs[0].end, segs[1].start);
        assert_eq!(segs[1].end, 10 << 20);
        assert_eq!(segs[1].start % 4096, 0);
        // Trop petit pour être coupé.
        let mut small = vec![Seg { start: 0, pos: 0, end: MIN_SPLIT, owner: Some(0) }];
        assert_eq!(take(&mut small, 1), None);
    }

    #[test]
    fn analyse_des_entetes() {
        assert_eq!(content_range("bytes 0-0/1234"), Some((0, 0, 1234)));
        assert_eq!(content_range("bytes 10-19/*"), None);
        assert_eq!(host_of("https://User@Exemple.fr:8080/a?b"), "exemple.fr:8080");
        assert_eq!(join("https://a.fr/x/y.zip", "/z.zip").as_deref(), Some("https://a.fr/z.zip"));
        assert_eq!(join("https://a.fr/x/y.zip", "z.zip").as_deref(), Some("https://a.fr/x/z.zip"));
        assert_eq!(join("https://a.fr/x", "//cdn.fr/f").as_deref(), Some("https://cdn.fr/f"));
    }

    #[test]
    fn referer_comme_le_navigateur() {
        let page = "https://User:pw@Site.fr/compte/factures?id=42#top";
        // Même origine : adresse complète, sans identifiants ni fragment.
        assert_eq!(referer_for(page, "https://site.fr/f.zip"), "https://site.fr/compte/factures?id=42");
        // Autre site : seulement l'origine.
        assert_eq!(referer_for(page, "https://cdn.fr/f.zip"), "https://site.fr/");
        assert_eq!(referer_for(page, "https://site.fr:8443/f.zip"), "https://site.fr/");
        // De https vers http : rien.
        assert_eq!(referer_for(page, "http://site.fr/f.zip"), "");
        // Pages qui ne sont pas des sites : rien.
        assert_eq!(referer_for("about:blank", "https://a.fr/"), "");
        assert_eq!(referer_for("", "https://a.fr/"), "");
        assert!(same_origin("https://a.fr/x", "https://A.fr/y"));
        assert!(!same_origin("https://a.fr/x", "http://a.fr/x"));
        assert!(!same_origin("https://a.fr/x", "https://b.a.fr/x"));
        assert!(!same_origin("", ""));
    }

    /// Petit serveur HTTP local qui gère les requêtes par morceaux (Range).
    pub(crate) fn server(data: Arc<Vec<u8>>, redirect_from: Option<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
        server_with(data, redirect_from, 0)
    }

    /// Même serveur ; les `cut` premières réponses s'arrêtent au milieu (connexion coupée).
    pub(crate) fn server_with(data: Arc<Vec<u8>>, redirect_from: Option<&'static str>, cut: usize) -> (String, Arc<Mutex<Vec<String>>>) {
        let cuts = Arc::new(AtomicU64::new(cut as u64));
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = format!("http://{}", l.local_addr().unwrap());
        let log = Arc::new(Mutex::new(Vec::new()));
        let log2 = log.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let (data, log, cuts) = (data.clone(), log2.clone(), cuts.clone());
                std::thread::spawn(move || {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut s = s;
                    loop {
                        let mut first = String::new();
                        if r.read_line(&mut first).unwrap_or(0) == 0 {
                            return;
                        }
                        let path = first.split(' ').nth(1).unwrap_or("/").to_string();
                        let (mut range, mut cookie) = (None, String::new());
                        loop {
                            let mut l = String::new();
                            if r.read_line(&mut l).unwrap_or(0) == 0 || l == "\r\n" {
                                break;
                            }
                            let low = l.to_ascii_lowercase();
                            if let Some(v) = low.strip_prefix("range: bytes=") {
                                let (a, b) = v.trim().split_once('-').unwrap();
                                range = Some((a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap()));
                            }
                            if low.starts_with("cookie:") {
                                cookie = l[7..].trim().to_string();
                            }
                        }
                        log.lock().unwrap().push(format!("{path} {cookie}"));
                        if redirect_from == Some(path.as_str()) {
                            let _ = s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /file\r\nContent-Length: 0\r\n\r\n");
                            continue;
                        }
                        let (a, b) = range.unwrap_or((0, data.len() - 1));
                        let body = &data[a..=b.min(data.len() - 1)];
                        let head = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{}/{}\r\nContent-Length: {}\r\nETag: \"v1\"\r\n\r\n",
                            a + body.len() - 1,
                            data.len(),
                            body.len()
                        );
                        // Une coupure de moins à faire (sans `fetch_update`, déprécié dans les dernières versions de Rust).
                        let cut = body.len() > 1 && {
                            let mut c = cuts.load(Ordering::Relaxed);
                            loop {
                                if c == 0 {
                                    break false;
                                }
                                match cuts.compare_exchange_weak(c, c - 1, Ordering::Relaxed, Ordering::Relaxed) {
                                    Ok(_) => break true,
                                    Err(now) => c = now,
                                }
                            }
                        };
                        if cut {
                            let _ = s.write_all(head.as_bytes());
                            let _ = s.write_all(&body[..body.len() / 2]);
                            let _ = s.shutdown(std::net::Shutdown::Both);
                            return;
                        }
                        if s.write_all(head.as_bytes()).is_err() || s.write_all(body).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (addr, log)
    }

    pub(crate) fn wait_result(rx: &std::sync::mpsc::Receiver<Update>) -> Update {
        loop {
            match rx.recv_timeout(Duration::from_secs(30)).expect("pas de réponse") {
                Update::Progress { .. } => continue,
                u => return u,
            }
        }
    }

    /// Requêtes limitées à 1 Mo (comme pour YouTube) : chaque morceau est demandé en plusieurs fois.
    #[test]
    fn requetes_de_taille_limitee() {
        let data: Arc<Vec<u8>> = Arc::new((0..(7u32 << 20) + 123).map(|i| (i.wrapping_mul(2246822519) >> 11) as u8).collect());
        let (addr, log) = server(data.clone(), None);
        let dir = std::env::temp_dir().join(format!("lynxi-accel-chunk-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("v.bin").display().to_string();
        let _ = std::fs::remove_file(&path);
        let p = probe(&format!("{addr}/file"), "", "", "test", 0).unwrap();
        log.lock().unwrap().clear();
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let notify: Notify = Arc::new(move |_, u| {
            let _ = tx.lock().unwrap().send(u);
        });
        let req = Request { id: 77, path: path.clone(), referrer: String::new(), user_agent: "test".into(), cookies: String::new(), connections: 3, probe: p, max_chunk: 1 << 20 };
        let ctl = Arc::new(AtomicU8::new(RUN));
        match run_blocking(req, None, ctl, &notify) {
            Update::Done(fin) => assert!(std::fs::read(&fin).unwrap() == *data),
            _ => panic!("échec"),
        }
        drop(rx);
        // Au moins une requête par Mo.
        assert!(log.lock().unwrap().len() >= 7, "{}", log.lock().unwrap().len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn telechargement_complet_puis_pause_et_reprise() {
        let data: Arc<Vec<u8>> = Arc::new((0..(9u32 << 20)).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect());
        let (addr, log) = server(data.clone(), Some("/go"));
        let dir = std::env::temp_dir().join(format!("lynxi-accel-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("f.bin").display().to_string();
        let _ = std::fs::remove_file(&path);

        // Redirection sur le même site : les cookies suivent.
        let p = probe(&format!("{addr}/go"), "s=1", "", "test", data.len() as u64).unwrap();
        assert_eq!(p.total, data.len() as u64);
        assert!(p.url.ends_with("/file") && p.same_host);
        assert!(probe(&format!("{addr}/go"), "", "", "test", 5).is_err());
        log.lock().unwrap().clear();

        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let notify: Notify = Arc::new(move |_, u| {
            let _ = tx.lock().unwrap().send(u);
        });
        let req = Request { id: 1, path: path.clone(), referrer: String::new(), user_agent: "test".into(), cookies: "s=1".into(), connections: 6, probe: p, max_chunk: 0 };

        // Pause tout de suite avec une limite de vitesse, puis reprise sans limite.
        set_limit(2 << 20);
        start(req.clone(), None, notify.clone());
        std::thread::sleep(Duration::from_millis(600));
        assert!(pause(1));
        assert!(matches!(wait_result(&rx), Update::Paused));
        set_limit(0);
        assert!(has_resume(&path));
        let r = load_resume(&path).unwrap();
        let done: u64 = r.segs.iter().map(|s| s.pos - s.start).sum();
        assert!(done > 0 && done < data.len() as u64, "{done}");
        assert!(take_paused(1).is_some());

        start(req, Some(r), notify);
        match wait_result(&rx) {
            Update::Done(fin) => {
                assert_eq!(fin, path);
                assert!(std::fs::read(&fin).unwrap() == *data);
            }
            _ => panic!("échec"),
        }
        assert!(!has_resume(&path));
        assert!(log.lock().unwrap().iter().all(|l| l.ends_with("s=1")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Noms avec accents, symboles et emoji (le bogue de la 0.14.2), et nom déjà pris : « (1) ».
    #[test]
    fn nom_avec_accents_et_fichier_deja_present() {
        let data: Arc<Vec<u8>> = Arc::new((0..(5u32 << 20) + 7).map(|i| (i.wrapping_mul(40503) >> 7) as u8).collect());
        let (addr, _) = server(data.clone(), None);
        let dir = std::env::temp_dir().join(format!("lynxi-accel-é-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let name = "QUI CONNAÎT ça — Ελληνικά 日本語 🎵.bin";
        std::fs::write(dir.join(name), b"ancien").unwrap();
        let path = dir.join(name).display().to_string();
        let p = probe(&format!("{addr}/file"), "", "", "test", data.len() as u64).unwrap();
        let notify: Notify = Arc::new(|_, _| {});
        let req = Request { id: 78, path: path.clone(), referrer: String::new(), user_agent: "test".into(), cookies: String::new(), connections: 4, probe: p, max_chunk: 0 };
        match run_blocking(req, None, Arc::new(AtomicU8::new(RUN)), &notify) {
            Update::Done(fin) => {
                assert_eq!(fin, dir.join("QUI CONNAÎT ça — Ελληνικά 日本語 🎵 (1).bin").display().to_string());
                assert!(std::fs::read(&fin).unwrap() == *data);
            }
            _ => panic!("échec"),
        }
        // Le fichier déjà là n'est pas touché, et il ne reste aucun fichier temporaire.
        assert_eq!(std::fs::read(&path).unwrap(), b"ancien");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Connexions coupées au milieu d'une réponse : le téléchargement reprend où il en était.
    #[test]
    fn connexions_coupees() {
        let data: Arc<Vec<u8>> = Arc::new((0..(6u32 << 20) + 99).map(|i| (i.wrapping_mul(97) >> 3) as u8).collect());
        let (addr, log) = server_with(data.clone(), None, 4);
        let dir = std::env::temp_dir().join(format!("lynxi-accel-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("c.bin").display().to_string();
        // La vérification demande un seul octet : elle n'est pas coupée.
        let p = probe(&format!("{addr}/file"), "", "", "test", 0).unwrap();
        let notify: Notify = Arc::new(|_, _| {});
        let req = Request { id: 79, path: path.clone(), referrer: String::new(), user_agent: "test".into(), cookies: String::new(), connections: 3, probe: p, max_chunk: 0 };
        match run_blocking(req, None, Arc::new(AtomicU8::new(RUN)), &notify) {
            Update::Done(fin) => assert!(std::fs::read(&fin).unwrap() == *data),
            Update::Failed(e) => panic!("échec : {e}"),
            _ => panic!("échec"),
        }
        assert!(log.lock().unwrap().len() >= 5);
        assert!(!has_resume(&path));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
