// Liens propres : retire des adresses les paramètres de pistage (utm_*, fbclid, gclid…)
// et saute les redirections des moteurs et réseaux sociaux (google.com/url?q=…).
// Même idée que « Copy Clean Link » de Brave et le « Query Parameter Stripping » de Firefox.

/// Paramètres retirés quel que soit le site.
const PARAMS: &[&str] = &[
    "fbclid", "gclid", "gclsrc", "dclid", "gbraid", "wbraid", "msclkid", "mc_eid", "mc_cid", "igshid", "igsh", "yclid",
    "twclid", "ttclid", "li_fat_id", "_hsenc", "_hsmi", "__hssc", "__hstc", "__hsfp", "hsctatracking", "mkt_tok",
    "oly_anon_id", "oly_enc_id", "rb_clickid", "s_cid", "vero_conv", "vero_id", "wickedid", "_openstat", "srsltid",
    "ga_source", "ga_medium", "ga_term", "ga_content", "ga_campaign", "ga_place", "epik", "pk_campaign", "pk_kwd",
    "pk_source", "pk_medium", "pk_content", "mtm_campaign", "mtm_source", "mtm_medium", "mtm_content", "mtm_keyword",
    "sc_cid", "__twitter_impression",
    "sr_share", "at_recipient_id", "at_recipient_list", "bsft_clkid", "bsft_uid", "guce_referrer", "guce_referrer_sig",
    "_branch_match_id", "_branch_referrer", "irclickid", "zanpid", "ef_id", "s_kwcid", "dm_i", "obOrigUrl",
];

/// Préfixes retirés (utm_source, utm_medium…).
const PREFIXES: &[&str] = &["utm_", "hmb_", "pk_", "mtm_", "stm_"];

/// Paramètres propres à certains sites (domaine, paramètres) : sur Amazon, « tag » est un code d'affiliation.
const SITE_PARAMS: &[(&str, &[&str])] = &[
    ("amazon.", &["pd_rd_r", "pd_rd_w", "pd_rd_wg", "pd_rd_i", "pf_rd_p", "pf_rd_r", "pf_rd_s", "pf_rd_t", "pf_rd_i", "pf_rd_m", "ref_", "_encoding", "psc", "content-id", "linkCode", "linkId", "tag", "ascsubtag", "qid", "sprefix", "crid", "dib", "dib_tag"]),
    ("youtube.com", &["feature", "pp", "si"]),
    ("youtu.be", &["feature", "si"]),
    ("instagram.com", &["igshid", "igsh"]),
    ("twitter.com", &["s", "t", "ref_src"]),
    ("x.com", &["s", "t", "ref_src"]),
    ("facebook.com", &["__tn__", "__cft__[0]", "eid", "refid", "mibextid", "rdid", "share_url"]),
    ("linkedin.com", &["trackingId", "refId", "lipi", "midToken", "midSig", "trk", "trkEmail", "eid"]),
    ("tiktok.com", &["_r", "_t", "is_from_webapp", "sender_device", "is_copy_url", "share_app_id", "share_link_id"]),
    ("reddit.com", &["share_id", "ref", "ref_source", "rdt"]),
    ("aliexpress.", &["spm", "scm", "algo_pvid", "algo_exp_id", "pdp_npi", "pdp_ext_f", "sk", "aff_trace_key", "aff_platform", "terminal_id", "gatewayAdapt"]),
    ("ebay.", &["_trkparms", "_trksid", "amdata", "mkcid", "mkevt", "mkrid", "campid", "toolid", "customid"]),
    ("spotify.com", &["si", "context", "nd"]),
    ("bing.com", &["form", "sp", "sc", "qs", "pq", "sk", "cvid", "ghsh", "ghacc", "ghpl"]),
];

/// Pages de redirection : (domaine, chemin, paramètre qui contient la vraie adresse).
const REDIRECTS: &[(&str, &str, &str)] = &[
    ("google.", "/url", "q"),
    ("google.", "/url", "url"),
    ("l.facebook.com", "/l.php", "u"),
    ("lm.facebook.com", "/l.php", "u"),
    ("l.instagram.com", "/", "u"),
    ("l.messenger.com", "/l.php", "u"),
    ("out.reddit.com", "/", "url"),
    ("www.youtube.com", "/redirect", "q"),
    ("youtube.com", "/redirect", "q"),
    ("steamcommunity.com", "/linkfilter/", "url"),
    ("steamcommunity.com", "/linkfilter/", "u"),
    ("away.vk.com", "/away.php", "to"),
    ("vk.com", "/away.php", "to"),
    ("t.umblr.com", "/redirect", "z"),
    ("slack-redir.net", "/link", "url"),
    ("disq.us", "/", "url"),
    ("deviantart.com", "/users/outgoing", ""),
];

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (b.get(i + 1).and_then(|c| hex(*c)), b.get(i + 2).and_then(|c| hex(*c))) {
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

/// Découpe une adresse http(s) : (début jusqu'au chemin compris, requête, ancre).
fn split(url: &str) -> Option<(&str, &str, &str)> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return None;
    }
    let (before_hash, hash) = match url.find('#') {
        Some(i) => (&url[..i], &url[i..]),
        None => (url, ""),
    };
    let (base, query) = match before_hash.find('?') {
        Some(i) => (&before_hash[..i], &before_hash[i + 1..]),
        None => (before_hash, ""),
    };
    Some((base, query, hash))
}

fn host_path(base: &str) -> (String, &str) {
    let rest = base.split_once("://").map(|x| x.1).unwrap_or(base);
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host).to_ascii_lowercase();
    (host, path)
}

fn host_matches(host: &str, pat: &str) -> bool {
    if pat.ends_with('.') {
        // « amazon. » : amazon.fr, www.amazon.co.uk…
        host.starts_with(pat) || host.contains(&format!(".{pat}"))
    } else {
        host == pat || host.ends_with(&format!(".{pat}"))
    }
}

/// Si l'adresse est une page de redirection connue, renvoie la vraie destination.
pub fn unwrap_redirect(url: &str) -> Option<String> {
    let (base, query, _) = split(url)?;
    let (host, path) = host_path(base);
    for (h, p, param) in REDIRECTS {
        if !host_matches(&host, h) || path != *p && !(p.ends_with('/') && path.starts_with(p)) {
            continue;
        }
        if param.is_empty() {
            // deviantart.com/users/outgoing?https://…
            let target = decode(query);
            if target.starts_with("https://") || target.starts_with("http://") {
                return Some(target);
            }
            continue;
        }
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            if k == *param {
                let target = decode(v);
                if target.starts_with("https://") || target.starts_with("http://") {
                    return Some(target);
                }
            }
        }
    }
    None
}

/// Adresse sans ses paramètres de pistage (None si rien à retirer).
pub fn strip(url: &str) -> Option<String> {
    let (base, query, hash) = split(url)?;
    if query.is_empty() {
        return None;
    }
    let (host, _) = host_path(base);
    let site: Vec<&str> = SITE_PARAMS.iter().filter(|(h, _)| host_matches(&host, h)).flat_map(|(_, p)| p.iter().copied()).collect();
    let mut removed = false;
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            let k = pair.split('=').next().unwrap_or("");
            let lk = decode(k).to_ascii_lowercase();
            let drop = !k.is_empty()
                && (PARAMS.iter().any(|p| p.eq_ignore_ascii_case(&lk))
                    || PREFIXES.iter().any(|p| lk.starts_with(p))
                    || site.iter().any(|p| p.eq_ignore_ascii_case(&lk) || (p.ends_with('_') && lk.starts_with(p))));
            removed |= drop;
            !drop
        })
        .collect();
    if !removed {
        return None;
    }
    let q = kept.join("&");
    Some(if q.is_empty() { format!("{base}{hash}") } else { format!("{base}?{q}{hash}") })
}

/// Adresse propre : redirections sautées puis paramètres de pistage retirés (None si déjà propre).
pub fn clean(url: &str) -> Option<String> {
    let mut cur = url.to_string();
    let mut changed = false;
    // Une redirection peut en contenir une autre (au plus 3).
    for _ in 0..3 {
        match unwrap_redirect(&cur) {
            Some(u) => {
                cur = u;
                changed = true;
            }
            None => break,
        }
    }
    if let Some(u) = strip(&cur) {
        cur = u;
        changed = true;
    }
    changed.then_some(cur)
}

/// Page AMP de Google (google.com/amp/s/…) : adresse de la vraie page.
pub fn de_amp(url: &str) -> Option<String> {
    let (base, _, _) = split(url)?;
    let (host, path) = host_path(base);
    if host_matches(&host, "google.") {
        if let Some(rest) = path.strip_prefix("/amp/s/") {
            // Il faut un vrai site derrière : « /amp/s/ » seul mènerait à une adresse vide.
            let site = rest.split('/').next().unwrap_or("");
            return (site.contains('.') && !site.starts_with('.')).then(|| format!("https://{}", &url[base.len() - rest.len()..]));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retire_le_pistage() {
        assert_eq!(strip("https://ex.com/a?utm_source=x&id=3&fbclid=abc#top").as_deref(), Some("https://ex.com/a?id=3#top"));
        assert_eq!(strip("https://ex.com/a?utm_source=x&utm_medium=y").as_deref(), Some("https://ex.com/a"));
        assert_eq!(strip("https://ex.com/a?id=3"), None);
        assert_eq!(strip("https://ex.com/a"), None);
        assert_eq!(strip("https://www.amazon.fr/dp/B00?tag=abc-21&th=1").as_deref(), Some("https://www.amazon.fr/dp/B00?th=1"));
        // « tag » n'est retiré que sur Amazon.
        assert_eq!(strip("https://blog.ex.com/?tag=rust"), None);
        assert_eq!(strip("https://www.youtube.com/watch?v=abc&si=xyz").as_deref(), Some("https://www.youtube.com/watch?v=abc"));
        assert_eq!(strip("ftp://ex.com/?utm_source=x"), None);
    }

    #[test]
    fn saute_les_redirections() {
        assert_eq!(
            clean("https://www.google.com/url?sa=t&q=https%3A%2F%2Fex.com%2Fp%3Futm_source%3Dg%26a%3D1&usg=x").as_deref(),
            Some("https://ex.com/p?a=1")
        );
        assert_eq!(clean("https://l.facebook.com/l.php?u=https%3A%2F%2Fex.com%2F&h=AT0").as_deref(), Some("https://ex.com/"));
        // Une redirection vers autre chose qu'une page web n'est pas suivie.
        assert_eq!(clean("https://www.google.com/url?q=javascript%3Aalert(1)"), None);
        assert_eq!(clean("https://www.google.com/search?q=rust"), None);
        assert_eq!(de_amp("https://www.google.com/amp/s/www.ex.com/article.amp").as_deref(), Some("https://www.ex.com/article.amp"));
        assert_eq!(de_amp("https://www.google.com/amp/s/google.com/a?b=1#c").as_deref(), Some("https://google.com/a?b=1#c"));
        assert_eq!(de_amp("https://www.google.com/amp/s/"), None);
        // Numéro de l'image d'une publication : utile, pas un pistage.
        assert_eq!(strip("https://www.instagram.com/p/abc/?img_index=3"), None);
    }
}
