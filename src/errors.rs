//! Messages d'erreur compréhensibles : une erreur technique (« os error 112 », « http status: 404 »,
//! « host not found »…) devient une phrase qui dit quoi faire, dans la langue de l'interface.

use crate::i18n;

/// Familles d'erreurs reconnues.
#[derive(Debug, PartialEq)]
enum Kind {
    Disk,
    Denied,
    Busy,
    Missing,
    NameTooLong,
    NoHost,
    Timeout,
    Cut,
    Tls,
    Http(u16),
    Login,
    Gone,
    Geo,
    Blocked,
    Damaged,
}

/// Code HTTP (3 chiffres) écrit après un des repères connus, s'il y en a un.
fn http_code(low: &str) -> Option<u16> {
    for mark in ["http status: ", "http error ", "status code ", "(http ", "http "] {
        if let Some(i) = low.find(mark) {
            let digits: String = low[i + mark.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<u16>() {
                if (400..600).contains(&n) {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn classify(raw: &str) -> Option<Kind> {
    let low = raw.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    // Erreurs de fichiers (codes Windows et messages de Rust/yt-dlp).
    if has(&["os error 112", "os error 39", "no space", "disk full", "not enough space", "pas assez de place"]) {
        return Some(Kind::Disk);
    }
    if has(&["os error 206", "name too long", "nom trop long"]) {
        return Some(Kind::NameTooLong);
    }
    if has(&["os error 32", "os error 33", "used by another process", "being used by another"]) {
        return Some(Kind::Busy);
    }
    if has(&["blocked by windows", "virus", "malicious", "blocked by policy"]) {
        return Some(Kind::Blocked);
    }
    if has(&["os error 5)", "access is denied", "access denied", "permission denied", "accès refusé"]) {
        return Some(Kind::Denied);
    }
    if low == "modified" || has(&["checksum mismatch", "bad signature", "empreinte"]) {
        return Some(Kind::Damaged);
    }
    // Vidéos (messages de yt-dlp).
    if has(&["sign in to confirm", "login required", "private video", "members-only", "requires authentication"]) {
        return Some(Kind::Login);
    }
    if has(&["not available in your country", "geo restrict", "geo-restrict", "blocked it in your country"]) {
        return Some(Kind::Geo);
    }
    if has(&["video unavailable", "has been removed", "no longer available", "account associated with this video has been terminated"]) {
        return Some(Kind::Gone);
    }
    // Réseau.
    if has(&["certificate", "tls", "ssl", "handshake"]) {
        return Some(Kind::Tls);
    }
    if has(&["host not found", "dns", "failed to lookup", "no such host", "name or service not known", "os error 11001", "getaddrinfo", "could not resolve"]) {
        return Some(Kind::NoHost);
    }
    if has(&["timed out", "timeout", "os error 10060", "trop de temps"]) {
        return Some(Kind::Timeout);
    }
    if let Some(code) = http_code(&low) {
        return Some(Kind::Http(code));
    }
    if has(&[
        "connection refused", "connection reset", "connection aborted", "connection closed", "broken pipe", "unexpected eof",
        "os error 10054", "os error 10061", "os error 10053", "os error 10051", "os error 10065", "network is unreachable",
        "network failed", "disconnected", "connexion perdue", "le serveur ne répond plus",
    ]) {
        return Some(Kind::Cut);
    }
    if has(&["os error 2)", "os error 3)", "cannot find the path", "cannot find the file", "no such file"]) {
        return Some(Kind::Missing);
    }
    None
}

fn message(lang: &str, kind: Kind) -> String {
    let t = |fr: &str| i18n::tr(lang, fr, &[]);
    match kind {
        Kind::Disk => t("Le disque est plein : libère de la place, puis réessaie."),
        Kind::Denied => t("Lynxi n'a pas le droit d'écrire à cet endroit : choisis un autre dossier, puis réessaie."),
        Kind::Busy => t("Le fichier est utilisé par un autre programme : ferme-le, puis réessaie."),
        Kind::Missing => t("Fichier ou dossier introuvable."),
        Kind::NameTooLong => t("Le nom du fichier est trop long : choisis un nom plus court ou un autre dossier."),
        Kind::NoHost => t("Le serveur est introuvable : vérifie ta connexion à Internet, puis réessaie."),
        Kind::Timeout => t("Le serveur met trop de temps à répondre : réessaie plus tard."),
        Kind::Cut => t("La connexion a été coupée : vérifie ta connexion à Internet, puis réessaie."),
        Kind::Tls => t("La connexion sécurisée avec le serveur a échoué (certificat non valide)."),
        Kind::Http(404 | 410) => t("Le fichier n'existe plus sur le serveur (erreur 404)."),
        Kind::Http(429) => t("Le serveur reçoit trop de demandes : réessaie dans quelques minutes."),
        Kind::Http(c @ (401 | 403)) => i18n::tr(lang, "Le serveur refuse l'accès (erreur {0}).", &[&c.to_string()]),
        Kind::Http(c) if c >= 500 => i18n::tr(lang, "Le serveur a un problème (erreur {0}) : réessaie plus tard.", &[&c.to_string()]),
        Kind::Http(c) => i18n::tr(lang, "Le serveur a refusé la demande (erreur {0}).", &[&c.to_string()]),
        Kind::Login => t("Ce site demande d'être connecté pour accéder à cette vidéo."),
        Kind::Gone => t("Cette vidéo n'est plus disponible."),
        Kind::Geo => t("Cette vidéo n'est pas disponible dans ton pays : essaie avec un onglet dans un autre pays."),
        Kind::Blocked => t("Windows a bloqué ce fichier (protection contre les virus)."),
        Kind::Damaged => t("Le fichier téléchargé est abîmé ou a été modifié : réessaie plus tard."),
    }
}

/// Détail technique gardé entre parenthèses : première ligne utile, sans « ERROR: », 150 caractères au plus.
fn detail(raw: &str) -> String {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let line = line.trim_start_matches("ERROR:").trim_start_matches("io:").trim();
    if line.chars().count() > 150 {
        format!("{}…", line.chars().take(150).collect::<String>())
    } else {
        line.to_string()
    }
}

/// Transforme une erreur technique en phrase compréhensible, dans la langue `lang`.
/// Un texte déjà prévu pour l'utilisateur (présent dans les traductions) est seulement traduit.
pub fn friendly(lang: &str, raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    if i18n::known(raw) {
        return i18n::tr(lang, raw, &[]);
    }
    match classify(raw) {
        Some(kind) => message(lang, kind),
        None => i18n::tr(lang, "Une erreur inattendue s'est produite ({0}).", &[&detail(raw)]),
    }
}

/// Raison d'échec d'un téléchargement WebView2 (COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON),
/// en mots que `friendly` reconnaît.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn webview_download_reason(code: i32) -> &'static str {
    match code {
        2 => "access denied",
        3 => "no space",
        4 => "name too long",
        6 | 8 | 9 => "blocked by windows",
        12 | 15 => "network failed",
        13 => "timed out",
        14 => "disconnected",
        20 => "http status: 401",
        21 => "certificate",
        22 => "http status: 403",
        29 => "Le téléchargement s'est arrêté brusquement : clique sur « Réessayer ».",
        _ => "Le téléchargement a échoué : clique sur « Réessayer ».",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn familles() {
        assert_eq!(classify("fichier impossible à créer : There is not enough space on the disk. (os error 112)"), Some(Kind::Disk));
        assert_eq!(classify("Access is denied. (os error 5)"), Some(Kind::Denied));
        assert_eq!(classify("http status: 404"), Some(Kind::Http(404)));
        assert_eq!(classify("ERROR: unable to download video data: HTTP Error 403: Forbidden"), Some(Kind::Http(403)));
        assert_eq!(classify("host not found"), Some(Kind::NoHost));
        assert_eq!(classify("timeout: global"), Some(Kind::Timeout));
        assert_eq!(classify("connexion perdue"), Some(Kind::Cut));
        assert_eq!(classify("ERROR: [youtube] abc: Sign in to confirm you're not a bot"), Some(Kind::Login));
        assert_eq!(classify("tout va bien"), None);
        // « os error 5 » ne doit pas être confondu avec « os error 53 ».
        assert_ne!(classify("os error 53"), Some(Kind::Denied));
    }

    #[test]
    fn traduit() {
        assert_eq!(friendly("en", "http status: 404"), "The file no longer exists on the server (error 404).");
        assert_eq!(friendly("en", "connexion perdue"), "The connection was lost: check your Internet connection, then try again.");
        assert!(friendly("en", "quelque chose de bizarre").contains("quelque chose de bizarre"));
        assert_eq!(friendly("fr", ""), "");
        for code in 0..30 {
            assert!(!friendly("de", webview_download_reason(code)).is_empty());
        }
    }
}
