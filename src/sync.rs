// Synchronisation des favoris et des mots de passe (et, si l'option est activée, de l'historique,
// de la liste de lecture, des notes et des onglets ouverts) entre plusieurs PC, sans serveur :
// un fichier chiffré (AES-256-GCM, clé tirée d'une phrase secrète avec PBKDF2) est déposé
// dans un dossier que tu synchronises toi-même (OneDrive, Google Drive, Dropbox, Syncthing, clé USB…).
// Personne d'autre que toi ne peut le lire : la phrase secrète ne quitte jamais ton PC.

use crate::passwords::{Login, Removed, Vault};
use crate::store::{now, Bookmark, Notes, ReadingItem, Store, Visit};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const MAGIC: &[u8; 8] = b"RFSYNC01";
const FILE: &str = "lynxi-sync.bin";
/// Tours de PBKDF2-HMAC-SHA256 (recommandation OWASP).
const ROUNDS: u32 = 600_000;
/// Les suppressions sont oubliées au bout de 180 jours.
const TOMB_DAYS: u64 = 180;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Payload {
    pub bookmarks: Vec<Bookmark>,
    pub removed_bookmarks: Vec<(String, u64)>,
    pub logins: Vec<Login>,
    pub removed_logins: Vec<Removed>,
    pub updated: u64,
    // ----- Synchronisation étendue (0.17) : absents des fichiers plus anciens. -----
    pub history: Vec<Visit>,
    pub removed_visits: Vec<(String, u64)>,
    pub history_cleared: u64,
    pub reading: Vec<ReadingItem>,
    pub removed_reading: Vec<(String, u64)>,
    pub notes: Notes,
    /// Chaque PC et ses onglets ouverts.
    pub devices: Vec<Device>,
    /// Onglets envoyés d'un PC à un autre, en attente d'être ouverts.
    pub mailbox: Vec<Sent>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub tabs: Vec<(String, String)>,
    pub time: u64,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Sent {
    pub from: String,
    pub url: String,
    pub title: String,
    pub time: u64,
}

/// Identifiant de ce PC pour la synchronisation (tiré au hasard la première fois).
pub fn device_id(profile: &Path) -> String {
    let path = profile.join("device.id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        if id.trim().len() >= 16 {
            return id.trim().to_string();
        }
    }
    let id: String = random::<12>().iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::fs::write(&path, &id);
    id
}

/// Nom de ce PC (montré sur les autres).
pub fn device_name() -> String {
    std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "PC".into())
}

/// Union de listes avec suppressions (adresse, date) : pour chaque adresse, l'élément le plus récent.
fn merge_tombs(a: &[(String, u64)], b: &[(String, u64)], cutoff: u64) -> HashMap<String, u64> {
    let mut m: HashMap<String, u64> = HashMap::new();
    for (u, t) in a.iter().chain(b) {
        if *t > cutoff {
            let e = m.entry(u.clone()).or_insert(0);
            *e = (*e).max(*t);
        }
    }
    m
}

/// Partie étendue de la fusion : historique, liste de lecture, notes, PC et onglets envoyés.
fn merge_more(a: &Payload, b: &Payload, out: &mut Payload) {
    let now = now();
    let cutoff = now.saturating_sub(TOMB_DAYS * 86_400);
    // Historique : union, sans les pages retirées ni ce qui précède un « Effacer tout ».
    let cleared = a.history_cleared.max(b.history_cleared);
    let rm_v: std::collections::HashSet<(String, u64)> = a.removed_visits.iter().chain(&b.removed_visits).cloned().collect();
    let mut seen = std::collections::HashSet::new();
    let mut history: Vec<Visit> = a.history.iter().chain(&b.history)
        .filter(|v| v.time > cleared && !rm_v.contains(&(v.url.clone(), v.time)))
        .filter(|v| seen.insert((v.url.clone(), v.time)))
        .cloned()
        .collect();
    history.sort_by(|x, y| y.time.cmp(&x.time));
    history.truncate(3000);
    out.history = history;
    let mut rm_v: Vec<(String, u64)> = rm_v.into_iter().filter(|(_, t)| *t > cleared).collect();
    rm_v.sort_by_key(|(_, t)| *t);
    if rm_v.len() > 2000 {
        rm_v.drain(..rm_v.len() - 2000);
    }
    out.removed_visits = rm_v;
    out.history_cleared = cleared;
    // Liste de lecture : la version la plus récente de chaque article ; « lu » sur un PC, lu partout.
    let rm_r = merge_tombs(&a.removed_reading, &b.removed_reading, cutoff);
    let mut reading: Vec<ReadingItem> = Vec::new();
    for r in a.reading.iter().chain(&b.reading) {
        if rm_r.get(&r.url).map(|t| *t >= r.time).unwrap_or(false) {
            continue;
        }
        match reading.iter_mut().find(|x| x.url == r.url) {
            Some(x) => x.read |= r.read,
            None => reading.push(r.clone()),
        }
    }
    reading.sort_by(|x, y| y.time.cmp(&x.time));
    out.reading = reading;
    out.removed_reading = rm_r.into_iter().collect();
    out.notes = if b.notes.time > a.notes.time { b.notes.clone() } else { a.notes.clone() };
    // PC : la dernière version de chacun ; ceux qui ne se sont pas synchronisés depuis 30 jours sont oubliés.
    let mut devices: Vec<Device> = Vec::new();
    for d in a.devices.iter().chain(&b.devices) {
        if d.time + 30 * 86_400 < now {
            continue;
        }
        match devices.iter_mut().find(|x| x.id == d.id) {
            Some(x) if d.time > x.time => *x = d.clone(),
            Some(_) => {}
            None => devices.push(d.clone()),
        }
    }
    out.devices = devices;
    // Onglets envoyés : gardés 14 jours au plus.
    let mut mailbox: Vec<Sent> = Vec::new();
    for m in a.mailbox.iter().chain(&b.mailbox) {
        if m.time + 14 * 86_400 >= now && !mailbox.iter().any(|x| x.from == m.from && x.url == m.url && x.time == m.time) {
            mailbox.push(m.clone());
        }
    }
    out.mailbox = mailbox;
}

/// Clé dérivée gardée en mémoire (la dérivation prend environ une demi-seconde).
static KEY: Mutex<Option<([u8; 16], u32, String, [u8; 32])>> = Mutex::new(None);

fn derive(pass: &str, salt: &[u8; 16], rounds: u32) -> [u8; 32] {
    let mut cached = KEY.lock().unwrap();
    if let Some((s, r, p, k)) = cached.as_ref() {
        if s == salt && *r == rounds && p == pass {
            return *k;
        }
    }
    let mut key = [0u8; 32];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pass.as_bytes(), salt, rounds, &mut key);
    *cached = Some((*salt, rounds, pass.to_string(), key));
    key
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).expect("générateur aléatoire indisponible");
    b
}

pub fn encrypt(payload: &Payload, pass: &str, salt: [u8; 16], rounds: u32) -> Vec<u8> {
    let key = derive(pass, &salt, rounds);
    let nonce: [u8; 12] = random();
    let plain = serde_json::to_vec(payload).unwrap_or_default();
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), plain.as_ref()).expect("chiffrement");
    let mut out = Vec::with_capacity(8 + 4 + 16 + 12 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&rounds.to_le_bytes());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

/// Déchiffre le fichier. Renvoie aussi son sel et son nombre de tours, à réutiliser à l'écriture.
pub fn decrypt(data: &[u8], pass: &str) -> Result<(Payload, [u8; 16], u32), String> {
    if data.len() < 40 || &data[..8] != MAGIC {
        return Err("fichier de synchronisation invalide".into());
    }
    let rounds = u32::from_le_bytes(data[8..12].try_into().unwrap());
    // Un fichier abîmé ou piégé pourrait demander des milliards de tours et bloquer Lynxi.
    if rounds == 0 || rounds > 10_000_000 {
        return Err("fichier de synchronisation invalide".into());
    }
    let salt: [u8; 16] = data[12..28].try_into().unwrap();
    let nonce = &data[28..40];
    let key = derive(pass, &salt, rounds);
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), &data[40..])
        .map_err(|_| "phrase secrète incorrecte".to_string())?;
    let payload = serde_json::from_slice(&plain).map_err(|_| "contenu illisible".to_string())?;
    Ok((payload, salt, rounds))
}

/// Fusionne deux états : le plus récent gagne, les suppressions sont respectées.
pub fn merge(a: &Payload, b: &Payload) -> Payload {
    let cutoff = now().saturating_sub(TOMB_DAYS * 86_400);

    let mut rm_bm: HashMap<&str, u64> = HashMap::new();
    for (url, t) in a.removed_bookmarks.iter().chain(&b.removed_bookmarks) {
        let e = rm_bm.entry(url).or_insert(0);
        *e = (*e).max(*t);
    }
    let mut bms: Vec<Bookmark> = Vec::new();
    for bm in a.bookmarks.iter().chain(&b.bookmarks) {
        if rm_bm.get(bm.url.as_str()).map(|t| *t >= bm.time).unwrap_or(false) {
            continue;
        }
        match bms.iter_mut().find(|x| x.url == bm.url) {
            Some(x) if bm.time > x.time => *x = bm.clone(),
            Some(_) => {}
            None => bms.push(bm.clone()),
        }
    }
    bms.sort_by(|x, y| y.time.cmp(&x.time));

    let mut rm_lg: HashMap<(&str, &str), u64> = HashMap::new();
    for r in a.removed_logins.iter().chain(&b.removed_logins) {
        let e = rm_lg.entry((&r.origin, &r.username)).or_insert(0);
        *e = (*e).max(r.time);
    }
    let changed = |l: &Login| l.modified.max(l.created);
    let mut logins: Vec<Login> = Vec::new();
    for l in a.logins.iter().chain(&b.logins) {
        if rm_lg.get(&(l.origin.as_str(), l.username.as_str())).map(|t| *t >= changed(l)).unwrap_or(false) {
            continue;
        }
        match logins.iter_mut().find(|x| x.origin == l.origin && x.username == l.username) {
            Some(x) => {
                let used = x.used.max(l.used);
                if changed(l) > changed(x) {
                    *x = l.clone();
                }
                x.used = used;
            }
            None => logins.push(l.clone()),
        }
    }

    let mut out = Payload {
        bookmarks: bms,
        removed_bookmarks: rm_bm.into_iter().filter(|(_, t)| *t > cutoff).map(|(u, t)| (u.to_string(), t)).collect(),
        logins,
        removed_logins: rm_lg
            .into_iter()
            .filter(|(_, t)| *t > cutoff)
            .map(|((o, u), t)| Removed { origin: o.to_string(), username: u.to_string(), time: t })
            .collect(),
        updated: now(),
        ..Default::default()
    };
    merge_more(a, b, &mut out);
    out
}

/// Phrase secrète, chiffrée par Windows dans le profil.
pub fn save_pass(profile: &Path, pass: &str) -> bool {
    match crate::passwords::protect(pass.as_bytes()) {
        Some(b) => std::fs::write(profile.join("sync.bin"), b).is_ok(),
        None => false,
    }
}
pub fn load_pass(profile: &Path) -> Option<String> {
    let b = std::fs::read(profile.join("sync.bin")).ok()?;
    String::from_utf8(crate::passwords::unprotect(&b)?).ok()
}
pub fn forget_pass(profile: &Path) {
    let _ = std::fs::remove_file(profile.join("sync.bin"));
}

pub fn sync_file(dir: &str) -> PathBuf {
    let path = Path::new(dir).join(FILE);
    // Fichier créé sous l'ancien nom (Lynxeye) : on le renomme.
    let old = Path::new(dir).join("lynxeye-sync.bin");
    if !path.exists() && old.exists() {
        let _ = std::fs::rename(&old, &path);
    }
    path
}

/// Synchronise maintenant. Renvoie un résumé (nombre de favoris et de mots de passe).
/// État local à synchroniser. `more` : historique, liste de lecture, notes et onglets en plus.
/// `history` : l'historique aussi (pas si « Effacer les données à la fermeture » est activé).
fn local_payload(st: &Store, v: &Vault, me: &str, more: bool, history: bool) -> Payload {
    let mut p = Payload {
        bookmarks: st.bookmarks.clone(),
        removed_bookmarks: st.removed_bookmarks.clone(),
        logins: v.logins.clone(),
        removed_logins: v.removed.clone(),
        updated: now(),
        ..Default::default()
    };
    if more {
        if history {
            p.history = st.history.clone();
            p.removed_visits = st.removed_visits.clone();
            p.history_cleared = st.history_cleared;
        }
        p.reading = st.reading.clone();
        p.removed_reading = st.removed_reading.clone();
        p.notes = st.notes.clone();
        p.devices = vec![Device { id: me.to_string(), name: device_name(), tabs: st.open_tabs.clone(), time: now() }];
        p.mailbox = st.outbox.iter().map(|(url, title)| Sent { from: me.to_string(), url: url.clone(), title: title.clone(), time: now() }).collect();
    }
    p
}

/// Synchronise maintenant. Renvoie un résumé (nombre de favoris et de mots de passe).
pub fn run(store: &Arc<Mutex<Store>>, vault: &Arc<Mutex<Vault>>, dir: &str, pass: &str) -> Result<(usize, usize), String> {
    let path = sync_file(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("dossier inaccessible : {e}"))?;
    let (remote, salt, rounds) = match std::fs::read(&path) {
        Ok(data) => decrypt(&data, pass)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Payload::default(), random(), ROUNDS),
        // Fichier occupé (OneDrive…) ou pas encore téléchargé : le croire vide effacerait ce que les autres PC y ont mis.
        Err(e) => return Err(format!("lecture impossible : {e}")),
    };
    let me = device_id(&crate::data_dir().join("profil"));
    let (more, history, sent) = {
        let st = store.lock().unwrap();
        (st.settings.sync_more, st.settings.sync_more && !st.settings.clear_on_exit, st.outbox.len())
    };
    let local = {
        let st = store.lock().unwrap();
        let v = vault.lock().unwrap();
        local_payload(&st, &v, &me, more, history)
    };
    let mut merged = merge(&local, &remote);
    // Onglets envoyés par un autre PC : ouverts ici, et retirés du fichier.
    let received: Vec<(String, String)> = if more {
        let r = merged.mailbox.iter().filter(|m| m.from != me).map(|m| (m.url.clone(), m.title.clone())).collect();
        merged.mailbox.retain(|m| m.from == me);
        r
    } else {
        Vec::new()
    };
    let counts = (merged.bookmarks.len(), merged.logins.len());

    // Écriture atomique dans le dossier synchronisé.
    // Un fichier créé avec moins de tours (ancienne version) est réécrit avec le nombre actuel.
    let data = encrypt(&merged, pass, salt, rounds.max(ROUNDS));
    crate::store::write_atomic(&path, &data).map_err(|e| format!("écriture impossible : {e}"))?;

    // Le chiffrement prend du temps : un favori ou un mot de passe ajouté (ou supprimé) pendant ce
    // temps ne doit pas être écrasé. On refusionne donc avec l'état actuel au moment d'appliquer ;
    // la prochaine synchronisation l'enverra dans le fichier.
    let mut st = store.lock().unwrap();
    let mut v = vault.lock().unwrap();
    let current = local_payload(&st, &v, &me, more, history);
    let merged = merge(&current, &merged);
    if more {
        // Les onglets envoyés sont dans le fichier : la boîte d'envoi est vidée.
        let n = sent.min(st.outbox.len());
        st.outbox.drain(..n);
        st.save_outbox();
        st.inbox.extend(received.into_iter().filter(|(u, _)| u.starts_with("https://") || u.starts_with("http://")));
        st.remote_tabs = merged.devices.iter().filter(|d| d.id != me && !d.tabs.is_empty()).map(|d| (d.name.clone(), d.tabs.clone())).collect();
        if history {
            let same = st.history.len() == merged.history.len()
                && st.history.iter().zip(&merged.history).all(|(a, b)| a.url == b.url && a.time == b.time);
            if !same {
                st.replace_history(merged.history.clone(), merged.removed_visits.clone(), merged.history_cleared);
            }
        }
        let same = st.reading.len() == merged.reading.len()
            && st.reading.iter().zip(&merged.reading).all(|(a, b)| a.url == b.url && a.read == b.read);
        if !same {
            st.replace_reading(merged.reading.clone(), merged.removed_reading.clone());
        }
        if merged.notes.time > st.notes.time {
            st.notes = merged.notes.clone();
            st.save_notes();
        }
    }
    {
        let changed = st.bookmarks.len() != merged.bookmarks.len()
            || st.bookmarks.iter().zip(&merged.bookmarks).any(|(a, b)| a.url != b.url || a.title != b.title);
        if changed || st.removed_bookmarks.len() != merged.removed_bookmarks.len() {
            st.replace_bookmarks(merged.bookmarks, merged.removed_bookmarks);
        }
        st.settings.sync_last = now();
        st.save_settings();
    }
    {
        let same = v.logins.len() == merged.logins.len()
            && merged.logins.iter().all(|m| v.logins.iter().any(|l| l.origin == m.origin && l.username == m.username && l.password == m.password && l.totp == m.totp));
        if !same || v.removed.len() != merged.removed_logins.len() {
            v.replace(merged.logins, merged.removed_logins);
        }
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bm(url: &str, time: u64) -> Bookmark {
        Bookmark { url: url.into(), title: url.into(), time, icon: String::new() }
    }
    fn lg(o: &str, u: &str, p: &str, t: u64) -> Login {
        Login { id: 0, origin: o.into(), username: u.into(), password: p.into(), created: t, used: t, modified: t, totp: String::new() }
    }

    #[test]
    fn chiffrement() {
        let p = Payload { bookmarks: vec![bm("https://a.fr", 1)], ..Default::default() };
        let data = encrypt(&p, "phrase secrète", [7; 16], 1000);
        let (back, salt, rounds) = decrypt(&data, "phrase secrète").unwrap();
        assert_eq!(back.bookmarks[0].url, "https://a.fr");
        assert_eq!((salt, rounds), ([7; 16], 1000));
        assert!(decrypt(&data, "mauvaise").is_err());
        // Fichier relu puis réécrit avec plus de tours : la clé gardée en mémoire ne doit pas resservir.
        assert!(decrypt(&data, "phrase secrète").is_ok());
        let again = encrypt(&p, "phrase secrète", [7; 16], 1500);
        *KEY.lock().unwrap() = None;
        assert!(decrypt(&again, "phrase secrète").is_ok());
    }

    #[test]
    fn fusion() {
        let t = now();
        let a = Payload {
            bookmarks: vec![bm("https://a.fr", t - 100), bm("https://b.fr", t - 100)],
            removed_bookmarks: vec![("https://c.fr".into(), t - 10)],
            logins: vec![lg("https://x.fr", "moi", "ancien", t - 100)],
            ..Default::default()
        };
        let b = Payload {
            bookmarks: vec![bm("https://c.fr", t - 50), bm("https://d.fr", t - 5)],
            removed_bookmarks: vec![("https://b.fr".into(), t - 20)],
            logins: vec![lg("https://x.fr", "moi", "nouveau", t - 1), lg("https://y.fr", "toi", "z", t - 1)],
            removed_logins: vec![Removed { origin: "https://y.fr".into(), username: "toi".into(), time: t - 50 }],
            ..Default::default()
        };
        let m = merge(&a, &b);
        let urls: Vec<_> = m.bookmarks.iter().map(|b| b.url.as_str()).collect();
        assert_eq!(urls, vec!["https://d.fr", "https://a.fr"]); // b et c supprimés
        assert_eq!(m.logins.len(), 2); // y.fr modifié après sa suppression : gardé
        assert_eq!(m.logins.iter().find(|l| l.origin == "https://x.fr").unwrap().password, "nouveau");
    }

    #[test]
    fn fusion_etendue() {
        let t = now();
        let v = |u: &str, time: u64| Visit { url: u.into(), title: String::new(), time };
        let a = Payload {
            history: vec![v("https://a.fr", t - 10), v("https://old.fr", t - 1000)],
            removed_visits: vec![("https://b.fr".into(), t - 20)],
            mailbox: vec![Sent { from: "pc1".into(), url: "https://envoi.fr".into(), title: String::new(), time: t }],
            ..Default::default()
        };
        let b = Payload {
            history: vec![v("https://b.fr", t - 20), v("https://c.fr", t - 5)],
            history_cleared: t - 500,
            notes: Notes { text: "liste de courses".into(), time: t },
            ..Default::default()
        };
        let m = merge(&a, &b);
        let urls: Vec<_> = m.history.iter().map(|v| v.url.as_str()).collect();
        // b.fr retiré, old.fr effacé par « Effacer tout l'historique » sur l'autre PC.
        assert_eq!(urls, vec!["https://c.fr", "https://a.fr"]);
        assert_eq!(m.notes.text, "liste de courses");
        assert_eq!(m.mailbox.len(), 1);
        // Un fichier d'une ancienne version (sans ces champs) se lit toujours.
        let old: Payload = serde_json::from_str(r#"{"bookmarks":[],"logins":[],"updated":1}"#).unwrap();
        assert!(old.history.is_empty() && old.devices.is_empty());
    }
}
