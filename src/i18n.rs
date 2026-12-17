// Langues de l'interface. Les textes sont écrits en français dans le code et les pages ;
// i18n/translations.json donne, pour chaque texte, sa traduction dans chaque langue.

use serde_json::{Map, Value};
use std::sync::OnceLock;

const SOURCE: &str = include_str!("../i18n/translations.json");

static DATA: OnceLock<Value> = OnceLock::new();

/// Traductions rangées par langue : { "languages": [...], "strings": { "en": { texte français: traduction } } }.
fn data() -> &'static Value {
    DATA.get_or_init(|| {
        let src: Value = serde_json::from_str(SOURCE).unwrap_or(Value::Null);
        let mut by_lang: Map<String, Value> = Map::new();
        if let Some(langs) = src["languages"].as_array() {
            for l in langs {
                if let Some(code) = l[0].as_str() {
                    by_lang.insert(code.to_string(), Value::Object(Map::new()));
                }
            }
        }
        if let Some(strings) = src["strings"].as_object() {
            for (fr, tr) in strings {
                for (code, text) in tr.as_object().into_iter().flatten() {
                    if let Some(Value::Object(m)) = by_lang.get_mut(code) {
                        m.insert(fr.clone(), text.clone());
                    }
                }
            }
        }
        serde_json::json!({ "languages": src["languages"], "strings": by_lang })
    })
}

/// Langues disponibles : (code, nom dans la langue elle-même).
pub fn languages() -> Vec<(String, String)> {
    data()["languages"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

fn supported(code: &str) -> bool {
    languages().iter().any(|(c, _)| c == code)
}

/// Langue à utiliser : celle choisie dans les Paramètres, ou celle du système (« auto »).
pub fn resolve(setting: &str) -> String {
    if setting != "auto" && supported(setting) {
        return setting.to_string();
    }
    // Sous Windows : la langue d'affichage (celle des menus de Windows), pas le format régional.
    #[cfg(windows)]
    {
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff;
        let code = match id {
            0x0c => "fr", 0x09 => "en", 0x0a => "es", 0x07 => "de", 0x10 => "it", 0x16 => "pt",
            0x19 => "ru", 0x04 => "zh", 0x11 => "ja", 0x39 => "hi", 0x01 => "ar", _ => "",
        };
        if supported(code) {
            return code.to_string();
        }
    }
    let sys = sys_locale::get_locale().unwrap_or_default().to_lowercase();
    let code: String = sys.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if supported(&code) { code } else { "en".into() }
}

/// Ce texte français fait-il partie des textes traduits ?
pub fn known(fr: &str) -> bool {
    data()["strings"]["en"].get(fr).is_some()
}

/// Traduit un texte français ; {0}, {1}… sont remplacés par `args`.
pub fn tr(lang: &str, fr: &str, args: &[&str]) -> String {
    let mut s = data()["strings"][lang][fr].as_str().unwrap_or(fr).to_string();
    for (i, a) in args.iter().enumerate() {
        s = s.replace(&format!("{{{i}}}"), a);
    }
    s
}

/// Script injecté dans chaque page de l'interface : traduit les textes et définit T().
pub fn script(lang: &str) -> String {
    let dict = &data()["strings"][lang];
    let dict = if dict.is_object() { dict.to_string() } else { "{}".into() };
    format!(
        r#"window.LANG = {lang:?}; window.L = {dict};
window.T = function (s) {{ var a = arguments; return (L[s] || s).replace(/\{{(\d)\}}/g, function (_, i) {{ return a[+i + 1]; }}); }};
(function () {{
  if (!Object.keys(L).length) return;
  function tr(n) {{
    if (n.nodeType === 3) {{ var k = n.nodeValue.trim(), v = L[k]; if (v && v !== k) n.nodeValue = n.nodeValue.replace(k, v); }}
    else if (n.nodeType === 1) {{
      ["title", "placeholder"].forEach(function (a) {{ var v = n.getAttribute(a), t = v && L[v]; if (t && t !== v) n.setAttribute(a, t); }});
      for (var c = n.firstChild; c; c = c.nextSibling) tr(c);
    }}
  }}
  new MutationObserver(function (ms) {{ ms.forEach(function (m) {{ if (m.type === "childList") m.addedNodes.forEach(tr); else tr(m.target); }}); }})
    .observe(document.documentElement, {{ subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["title", "placeholder"] }});
  document.addEventListener("DOMContentLoaded", function () {{ tr(document.documentElement); }});
}})();"#
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn traductions() {
        assert_eq!(super::tr("en", "Nouvel onglet", &[]), "New tab");
        assert_eq!(super::tr("de", "Rechercher avec {0}", &["Google"]), "Mit Google suchen");
        assert_eq!(super::tr("fr", "Nouvel onglet", &[]), "Nouvel onglet");
        assert_eq!(super::resolve("ja"), "ja");
        assert!(super::languages().len() >= 10);
    }

    /// Chaque texte est traduit dans toutes les langues (sauf le français, langue d'origine).
    #[test]
    fn toutes_les_langues() {
        let src: serde_json::Value = serde_json::from_str(super::SOURCE).expect("i18n/translations.json invalide");
        let langs: Vec<&str> = src["languages"].as_array().unwrap().iter().filter_map(|l| l[0].as_str()).filter(|c| *c != "fr").collect();
        for (fr, tr) in src["strings"].as_object().unwrap() {
            for l in &langs {
                assert!(tr[*l].as_str().map(|t| !t.is_empty()).unwrap_or(false), "« {fr} » : traduction {l} manquante");
            }
        }
    }
}
