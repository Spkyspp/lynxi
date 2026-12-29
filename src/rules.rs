// Mac et Linux : blocage des pubs, des traqueurs et des cookies tiers par WebKit lui-même.
//
// WebView2 demande à Lynxi son avis pour chaque requête (win.rs) ; WebKit, non : il veut toutes les règles d'avance,
// en JSON, et les applique seul. On convertit donc les mêmes listes (domaines d'adblock.rs, listes de filters.rs) dans
// ce format. WebKit les compile une fois (quelques secondes, en arrière-plan) et garde le résultat sur le disque.
// Une seule chose se perd : WebKit ne dit pas ce qu'il a bloqué, il n'y a donc pas de compteur.

use adblock::content_blocking::{CbAction, CbLoadType, CbRule, CbTrigger, CbType};
use adblock::lists::{FilterSet, ParseOptions};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// WebKit refuse une liste plus longue.
const MAX_RULES: usize = 150_000;

/// À changer quand la conversion change : les règles déjà compilées sont alors refaites.
const VERSION: &str = "1";

/// Une liste de règles prête pour WebKit : son nom (qui change avec son contenu) et son fichier JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleList {
    pub id: String,
    pub path: PathBuf,
    /// Bloqueur de pubs : retirée des sites où il est désactivé. Les autres (réseau de la maison, cookies tiers) restent.
    pub ads: bool,
}

fn rule(url_filter: String, typ: CbType, load: Vec<CbLoadType>) -> CbRule {
    CbRule { action: CbAction { typ, selector: None }, trigger: CbTrigger { url_filter, load_type: load, ..Default::default() } }
}

/// « ads.example.com » et ses sous-domaines.
fn domain_filter(d: &str) -> String {
    format!("^https?://([^/]+\\.)?{}[:/]", d.replace('.', "\\."))
}

/// Règles des listes de filtres : (blocages puis exceptions, exceptions seules). Les règles « ## » n'y sont pas : filters.rs s'en charge.
fn from_lists(texts: &[String]) -> (Vec<CbRule>, Vec<CbRule>) {
    let mut fs = FilterSet::new(true);
    for t in texts {
        // Lignes « ## » enlevées tout de suite : elles seraient converties pour rien.
        let network: String = t.lines().filter(|l| !l.contains("##") && !l.contains("#@#") && !l.contains("#?#") && !l.contains("#$#")).collect::<Vec<_>>().join("\n");
        fs.add_filter_list(network, ParseOptions::default());
    }
    let mut rules = fs.into_content_blocking().map(|r| r.0).unwrap_or_default();
    rules.retain(|r| !matches!(r.action.typ, CbType::CssDisplayNone));
    let exceptions: Vec<CbRule> = rules.iter().filter(|r| matches!(r.action.typ, CbType::IgnorePreviousRules)).cloned().collect();
    // Trop de règles : on en retire du milieu, jamais les exceptions (à la fin), sinon des sites seraient cassés.
    if rules.len() > MAX_RULES {
        let blocks = rules.len() - exceptions.len();
        rules.drain(MAX_RULES.saturating_sub(exceptions.len()).min(blocks)..blocks);
    }
    (rules, exceptions)
}

/// Domaines de la liste intégrée, sans ceux dont un parent y est déjà.
fn from_domains(exceptions: &[CbRule]) -> Vec<CbRule> {
    let mut all: Vec<&str> = crate::adblock::domains().filter(|d| d.is_ascii() && !d.split_once('.').is_some_and(|(_, up)| crate::adblock::is_blocked(up))).collect();
    all.sort_unstable();
    all.truncate(MAX_RULES.saturating_sub(exceptions.len()));
    let mut rules: Vec<CbRule> = all.iter().map(|d| rule(domain_filter(d), CbType::Block, vec![CbLoadType::ThirdParty])).collect();
    rules.extend(exceptions.iter().cloned());
    rules
}

/// Adresses de la box et des appareils de la maison (voir threats::reaches_home).
const HOME: &[&str] = &[
    "^https?://localhost[:/]", "^https?://127\\.[0-9]+\\.[0-9]+\\.[0-9]+[:/]", "^https?://\\[::1\\]", "^https?://0\\.0\\.0\\.0[:/]",
    "^https?://10\\.[0-9]+\\.[0-9]+\\.[0-9]+[:/]", "^https?://192\\.168\\.[0-9]+\\.[0-9]+[:/]", "^https?://169\\.254\\.[0-9]+\\.[0-9]+[:/]",
    "^https?://172\\.1[6-9]\\.[0-9]+\\.[0-9]+[:/]", "^https?://172\\.2[0-9]\\.[0-9]+\\.[0-9]+[:/]", "^https?://172\\.3[01]\\.[0-9]+\\.[0-9]+[:/]",
    "^https?://[^/:]+\\.local[:/]",
];

/// Protections qui restent même là où le bloqueur est désactivé.
fn always(third_party_cookies: bool) -> Vec<CbRule> {
    let mut out: Vec<CbRule> = HOME
        .iter()
        .map(|h| {
            let mut r = rule(h.to_string(), CbType::Block, vec![CbLoadType::ThirdParty]);
            // Une page de la maison (ou un fichier) peut parler aux autres appareils de la maison.
            r.trigger.unless_top_url = Some(HOME.iter().map(|s| s.to_string()).chain(["^file:".to_string()]).collect());
            r
        })
        .collect();
    if third_party_cookies {
        out.push(rule(".*".into(), CbType::BlockCookies, vec![CbLoadType::ThirdParty]));
    }
    out
}

fn id_of(name: &str, parts: &[&str]) -> String {
    let mut h = Sha256::new();
    h.update(VERSION);
    h.update(env!("CARGO_PKG_VERSION"));
    for p in parts {
        h.update([0]);
        h.update(p.as_bytes());
    }
    format!("lynxi-{name}-{}", h.finalize().iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}

/// Écrit les règles (sauf si elles sont déjà là) et renvoie les listes à donner à WebKit. À appeler dans un fil d'arrière-plan.
/// `texts` : listes de filtres et filtres personnels ; `ads` : bloqueur activé.
pub fn build(dir: &Path, texts: &[String], ads: bool, third_party_cookies: bool) -> Vec<RuleList> {
    let _ = std::fs::create_dir_all(dir);
    let refs: Vec<&str> = texts.iter().map(|s| s.as_str()).collect();
    let mut lists = vec![(id_of("base", &[if third_party_cookies { "cookies" } else { "" }]), false)];
    if ads {
        lists.push((id_of("domains", &refs), true));
        lists.push((id_of("filters", &refs), true));
    }
    let out: Vec<RuleList> = lists.into_iter().map(|(id, ads)| RuleList { path: dir.join(format!("{id}.json")), id, ads }).collect();
    let write = |l: &RuleList, rules: &[CbRule]| {
        let json = serde_json::to_vec(rules).unwrap_or_default();
        let tmp = l.path.with_extension("tmp");
        let _ = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &l.path));
    };
    if !out[0].path.exists() {
        write(&out[0], &always(third_party_cookies));
    }
    if ads && !(out[1].path.exists() && out[2].path.exists()) {
        let (rules, exceptions) = from_lists(texts);
        write(&out[1], &from_domains(&exceptions));
        write(&out[2], &rules);
    }
    // Anciennes versions des listes.
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("lynxi-") && name.ends_with(".json") && !out.iter().any(|l| l.path == e.path()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    // WebKit refuse une liste vide.
    out.into_iter().filter(|l| std::fs::metadata(&l.path).is_ok_and(|m| m.len() > 2)).collect()
}

/// Les listes de la dernière fois, sans rien recalculer : elles protègent les premières pages pendant que `build`
/// relit les filtres.
pub fn last(dir: &Path, ads: bool) -> Vec<RuleList> {
    let mut out: Vec<RuleList> = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(id) = name.strip_suffix(".json").filter(|n| n.starts_with("lynxi-")) else { continue };
        let base = id.starts_with("lynxi-base-");
        if (base || ads) && e.metadata().is_ok_and(|m| m.len() > 2) {
            out.push(RuleList { id: id.to_string(), path: e.path(), ads: !base });
        }
    }
    out.sort_by_key(|l| (l.ads, l.id.clone()));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion() {
        let dir = std::env::temp_dir().join(format!("lynxi-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let texts = vec!["||ads.example.com^\n@@||ads.example.com/ok.js\nexample.org##.banner".to_string()];
        let lists = build(&dir, &texts, true, true);
        assert_eq!(lists.iter().map(|l| l.ads).collect::<Vec<_>>(), [false, true, true]);
        assert_eq!(last(&dir, true).len(), 3);
        assert!(last(&dir, false) == lists[..1]);
        let read = |i: usize| -> Vec<CbRule> { serde_json::from_slice(&std::fs::read(&lists[i].path).unwrap()).unwrap() };
        // Les filtres : un blocage, puis l'exception (l'ordre compte pour WebKit). Rien pour « ## ».
        let f = read(2);
        assert!(matches!(f[0].action.typ, CbType::Block) && matches!(f[1].action.typ, CbType::IgnorePreviousRules), "{f:?}");
        assert!(!f.iter().any(|r| matches!(r.action.typ, CbType::CssDisplayNone)));
        // Les domaines : l'exception s'y applique aussi, et la limite de WebKit est respectée.
        let d = read(1);
        assert!(d.len() > 50_000 && d.len() <= MAX_RULES, "{}", d.len());
        assert!(matches!(d.last().unwrap().action.typ, CbType::IgnorePreviousRules));
        assert!(read(0).iter().any(|r| matches!(r.action.typ, CbType::BlockCookies)));
        // Même contenu : mêmes noms, rien n'est refait. Autre contenu : autres noms, anciens fichiers retirés.
        assert_eq!(build(&dir, &texts, true, true), lists);
        let other = build(&dir, &["||pub.example.net^".to_string()], true, false);
        assert!(other.iter().all(|l| !lists.contains(l)));
        assert!(!lists[2].path.exists());
        assert_eq!(build(&dir, &texts, false, true).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn domaine() {
        assert_eq!(domain_filter("ads.ex.com"), "^https?://([^/]+\\.)?ads\\.ex\\.com[:/]");
    }
}
