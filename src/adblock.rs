#![cfg_attr(not(windows), allow(dead_code))]
// Bloqueur de pubs et de traqueurs.
// Liste : StevenBlack/hosts (licence MIT), ~47 000 domaines, compressée dans l'exécutable.
// Un domaine bloqué bloque aussi tous ses sous-domaines.

use std::collections::HashSet;
use std::sync::OnceLock;

static LIST: OnceLock<HashSet<Box<str>>> = OnceLock::new();

fn list() -> &'static HashSet<Box<str>> {
    LIST.get_or_init(|| {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!("../assets/blocklist.txt.z"))
            .unwrap_or_default();
        String::from_utf8_lossy(&raw).lines().map(Box::from).collect()
    })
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

/// Les requêtes vers le même site que la page ne sont jamais bloquées.
pub fn same_site(a: &str, b: &str) -> bool {
    base_domain(a) == base_domain(b)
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
        assert!(same_site("r3.googlevideo.com", "googlevideo.com"));
    }
}
