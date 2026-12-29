#![cfg_attr(not(windows), allow(dead_code))]
// Bloqueur de pubs et de traqueurs.
// Liste : StevenBlack/hosts (MIT) + 1Hosts Lite (MPL-2.0) + régies de pop-unders ajoutées à la
// main, ~136 000 domaines compressés dans l'exécutable (regénérée par tools/blocklist/build.py).
// Un domaine bloqué bloque aussi tous ses sous-domaines.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static LIST: OnceLock<HashSet<&'static str>> = OnceLock::new();

fn list() -> &'static HashSet<&'static str> {
    LIST.get_or_init(|| {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!("../assets/blocklist.txt.z"))
            .unwrap_or_default();
        // Le texte reste en mémoire pendant toute la vie du programme : la table pointe dedans
        // (pas une allocation par domaine).
        let text: &'static str = Box::leak(String::from_utf8_lossy(&raw).into_owned().into_boxed_str());
        text.lines().filter(|l| !l.is_empty()).collect()
    })
}

/// Charge la liste en arrière-plan au démarrage, pour que la première page ne l'attende pas.
pub fn warm_up() {
    std::thread::spawn(|| {
        list();
    });
}

/// Tous les domaines de la liste (Mac et Linux : voir rules.rs).
#[cfg(not(windows))]
pub fn domains() -> impl Iterator<Item = &'static str> {
    list().iter().copied()
}

/// Le domaine (ou un de ses parents) est-il dans la liste ?
pub fn is_blocked(host: &str) -> bool {
    let list = list();
    let mut h = host;
    loop {
        if list.contains(h) {
            return true;
        }
        match h.find('.') {
            Some(i) if h[i + 1..].contains('.') => h = &h[i + 1..],
            _ => return false,
        }
    }
}

/// Nom d'hôte d'une adresse, en minuscules, sans port ni identifiants.
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map(|(_, r)| r).unwrap_or(url);
    let auth = rest.split(['/', '?', '#']).next().unwrap_or("");
    let auth = auth.rsplit_once('@').map(|(_, h)| h).unwrap_or(auth);
    let host = if auth.starts_with('[') {
        auth.split(']').next().unwrap_or(auth)
    } else {
        auth.split(':').next().unwrap_or(auth)
    };
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// Domaine principal approximatif (« youtube.com » pour « www.youtube.com », « bbc.co.uk »…).
pub fn base_domain(host: &str) -> &str {
    // Une adresse IP n'a pas de domaine : « 192.168.1.1 » et « 10.0.1.1 » sont deux appareils différents.
    if host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok() {
        return host;
    }
    let parts: Vec<&str> = host.split('.').collect();
    if parts.len() <= 2 {
        return host;
    }
    let n = parts.len();
    let second = parts[n - 2];
    let take = if parts[n - 1].len() == 2 && ["co", "com", "org", "net", "gouv", "gov", "ac", "edu"].contains(&second) {
        3
    } else {
        2
    };
    let skip: usize = parts[..n - take].iter().map(|p| p.len() + 1).sum();
    &host[skip..]
}

/// Même site d'après la vraie liste des suffixes publics : « a.github.io » et « b.github.io » appartiennent à
/// deux personnes différentes. Pour ce qui est secret (codes de validation), `same_site` est trop large.
pub fn same_owner(a: &str, b: &str) -> bool {
    if a == b {
        return !a.is_empty();
    }
    let ip = |h: &str| h.starts_with('[') || h.parse::<std::net::Ipv4Addr>().is_ok();
    if ip(a) || ip(b) {
        return false;
    }
    matches!((psl::domain_str(a), psl::domain_str(b)), (Some(x), Some(y)) if x == y)
}

/// Les requêtes vers le même site que la page ne sont jamais bloquées.
pub fn same_site(a: &str, b: &str) -> bool {
    base_domain(a) == base_domain(b)
}

/// Liens de suivi sur lesquels on clique exprès (affiliation, lettres d'information, annonces de
/// Google) : ils sont dans les listes comme traqueurs, mais bloquer le clic casserait le lien.
const CLICK_REDIRECTS: &[&str] = &[
    "googleadservices.com", "doubleclick.net", "dartsearch.net", "redirectingat.com", "skimresources.com",
    "anrdoezrs.net", "dpbolvw.net", "jdoqocy.com", "kqzyfj.com", "tkqlhce.com", "emjcd.com", "awin1.com",
    "linksynergy.com", "shareasale.com", "prf.hn", "tradedoubler.com", "awstrack.me", "hubspotlinks.com",
    "redditmail.com", "sjv.io", "pxf.io", "ojrq.net", "avantlink.com", "pntra.com", "pjtra.com", "pjatr.com",
    "webgains.com", "effiliation.com", "list-manage.com", "sendgrid.net", "mandrillapp.com", "mjt.lu",
];

fn is_click_redirect(host: &str) -> bool {
    CLICK_REDIRECTS.iter().any(|d| host == *d || host.strip_suffix(d).is_some_and(|p| p.ends_with('.')))
}

/// Une page veut ouvrir `target` dans un nouvel onglet, ou y envoyer l'onglet sans que
/// l'utilisateur l'ait demandé (pop-under, redirection forcée vers une pub) : à bloquer ?
pub fn blocks_page(target: &str, page: &str) -> bool {
    !target.is_empty() && !same_site(target, page) && is_blocked(target) && !is_click_redirect(target)
}

/// Nombre d'éléments bloqués sur la page actuelle de chaque onglet (bouclier).
static COUNTS: Mutex<Option<HashMap<u32, u32>>> = Mutex::new(None);

/// Un élément de plus bloqué dans l'onglet : renvoie le nouveau total.
pub fn count_block(tab: u32) -> u32 {
    let mut c = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
    let n = c.get_or_insert_with(HashMap::new).entry(tab).or_insert(0);
    *n += 1;
    *n
}

/// Nouvelle page dans l'onglet : le compteur repart de zéro.
pub fn reset_count(tab: u32) {
    if let Some(c) = COUNTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        c.remove(&tab);
    }
}

/// Onglets que Lynxi lui-même est en train de faire changer de page (barre d'adresse, favori,
/// Précédent, Actualiser…) : ces navigations ne sont jamais bloquées, même vers un domaine de la liste.
static EXPECTED: Mutex<Option<HashMap<u32, Instant>>> = Mutex::new(None);

pub fn expect_navigation(tab: u32) {
    EXPECTED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(tab, Instant::now());
}

/// La navigation qui commence dans l'onglet vient-elle de Lynxi (demandée il y a moins de 5 s) ?
pub fn take_expected(tab: u32) -> bool {
    let mut e = EXPECTED.lock().unwrap_or_else(|e| e.into_inner());
    e.as_mut()
        .and_then(|m| m.remove(&tab))
        .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
}

/// Script injecté sur YouTube : saute les pubs vidéo et masque les bannières.
pub const YOUTUBE_JS: &str = r#"(() => {
  if (window.__rfYt) return; window.__rfYt = 1;
  const css = document.createElement("style");
  css.textContent = `#masthead-ad, #player-ads, .ytp-ad-overlay-container, .ytp-ad-overlay-slot,
    ytd-ad-slot-renderer, ytd-promoted-sparkles-web-renderer, ytd-display-ad-renderer, ytd-banner-promo-renderer,
    ytd-in-feed-ad-layout-renderer, ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"],
    ytd-rich-item-renderer:has(ytd-ad-slot-renderer) { display: none !important; }`;
  (document.head || document.documentElement).appendChild(css);
  setInterval(() => {
    const skip = document.querySelector(".ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern");
    if (skip) skip.click();
    const player = document.querySelector(".html5-video-player.ad-showing");
    const v = player && player.querySelector("video");
    if (v && isFinite(v.duration) && v.duration > 0) { v.muted = true; v.currentTime = Math.max(v.duration - 0.1, 0); }
  }, 300);
})();"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meme_proprietaire() {
        assert!(same_owner("login.exemple.fr", "exemple.fr"));
        assert!(same_owner("compte.site.co.uk", "www.site.co.uk"));
        assert!(!same_owner("a.co.uk", "b.co.uk"));
        assert!(!same_owner("moi.github.io", "pirate.github.io"));
        assert!(same_owner("192.168.1.1", "192.168.1.1"));
        assert!(!same_owner("10.0.0.1", "10.9.0.1"));
        assert!(!same_owner("", ""));
    }

    #[test]
    fn bloque() {
        assert!(is_blocked("doubleclick.net"));
        assert!(is_blocked("ad.doubleclick.net"));
        assert!(is_blocked("pagead2.googlesyndication.com"));
        assert!(!is_blocked("www.youtube.com"));
        assert!(!is_blocked("fr.wikipedia.org"));
        assert!(!is_blocked("com"));
        assert_eq!(host_of("https://User@WWW.Exemple.fr:8080/a?b"), "www.exemple.fr");
        assert_eq!(base_domain("www.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(base_domain("i.ytimg.com"), "ytimg.com");
        assert_eq!(base_domain("192.168.1.1"), "192.168.1.1");
        assert!(same_site("r3.googlevideo.com", "googlevideo.com"));
    }

    #[test]
    fn regies_pop_unders() {
        for d in ["syndication.exoclick.com", "a.magsrv.com", "cdn.tsyndicate.com", "www.adsterra.com", "popads.net",
            "c.popcash.net", "ads.trafficjunky.net", "monetag.com", "a.realsrv.com", "juicyads.com"] {
            assert!(is_blocked(d), "{d}");
        }
        // Sites et services ordinaires : jamais bloqués.
        for d in ["www.google.com", "fonts.googleapis.com", "www.gstatic.com", "cdnjs.cloudflare.com", "cdn.jsdelivr.net",
            "github.com", "discord.com", "www.reddit.com", "x.com", "www.paypal.com", "js.stripe.com", "www.recaptcha.net",
            "hcaptcha.com", "challenges.cloudflare.com", "accounts.google.com", "login.microsoftonline.com",
            "i.ytimg.com", "www.lemonde.fr", "www.leboncoin.fr", "www.amazon.fr", "m.media-amazon.com", "www.twitch.tv"] {
            assert!(!is_blocked(d), "{d}");
        }
    }

    #[test]
    fn pages_bloquees() {
        assert!(blocks_page("a.magsrv.com", "streaming.example"));
        assert!(!blocks_page("magsrv.com", "www.magsrv.com"));
        assert!(!blocks_page("www.wikipedia.org", "streaming.example"));
        // Un lien d'affiliation ou d'annonce Google sur lequel on clique reste utilisable.
        assert!(!blocks_page("go.redirectingat.com", "blog.example"));
        assert!(!blocks_page("www.googleadservices.com", "www.google.com"));
        assert!(!is_click_redirect("notdoubleclick.net"));
        assert!(!blocks_page("", "streaming.example"));
    }

    #[test]
    fn compteurs_et_navigations_attendues() {
        reset_count(7);
        assert_eq!(count_block(7), 1);
        assert_eq!(count_block(7), 2);
        reset_count(7);
        assert_eq!(count_block(7), 1);
        assert!(!take_expected(8));
        expect_navigation(8);
        assert!(take_expected(8));
        assert!(!take_expected(8));
    }
}
