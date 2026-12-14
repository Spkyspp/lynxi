// Suggestions de recherche fournies par le moteur (comme dans Firefox).
// Récupérées dans un fil d'exécution séparé pour ne jamais bloquer la fenêtre.

use serde_json::Value;
use std::time::Duration;

/// Adresse de l'API de suggestions de chaque moteur.
/// Adresse des suggestions du moteur, dans la langue de l'interface (`lang` : « fr », « en »…).
pub fn endpoint(engine: &str, lang: &str) -> Option<String> {
    let lang = if lang.chars().all(|c| c.is_ascii_alphabetic()) && !lang.is_empty() { lang } else { "en" };
    Some(match engine {
        "google" => format!("https://suggestqueries.google.com/complete/search?client=firefox&hl={lang}&ie=utf-8&oe=utf-8&q="),
        "bing" => format!("https://api.bing.com/osjson.aspx?mkt={}&query=", match lang {
            "fr" => "fr-FR", "de" => "de-DE", "es" => "es-ES", "it" => "it-IT", "pt" => "pt-BR", "ru" => "ru-RU",
            "zh" => "zh-CN", "ja" => "ja-JP", "hi" => "hi-IN", "ar" => "ar-SA", _ => "en-US",
        }),
        "ddg" => "https://duckduckgo.com/ac/?type=list&q=".to_string(),
        "qwant" => format!("https://api.qwant.com/v3/suggest?locale={}&q=", match lang {
            "fr" => "fr_FR", "de" => "de_DE", "es" => "es_ES", "it" => "it_IT", "pt" => "pt_PT", _ => "en_US",
        }),
        _ => return None,
    })
}

fn agent() -> ureq::Agent {
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(3)))
        .user_agent("Mozilla/5.0 Lynxi");
    #[cfg(windows)]
    let cfg = cfg.tls_config(
        ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    cfg.build().new_agent()
}

/// Récupère jusqu'à `max` suggestions (format OpenSearch ou format Qwant).
pub fn fetch(engine: &str, lang: &str, encoded_query: &str, max: usize) -> Vec<String> {
    let Some(base) = endpoint(engine, lang) else { return Vec::new() };
    let url = format!("{base}{encoded_query}");
    let Ok(mut resp) = agent().get(&url).call() else { return Vec::new() };
    let Ok(body) = resp.body_mut().with_config().limit(200_000).read_to_string() else { return Vec::new() };
    parse(&body, max)
}

pub fn parse(body: &str, max: usize) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    let items: Vec<String> = if let Some(list) = v.get(1).and_then(|l| l.as_array()) {
        // OpenSearch : ["requête", ["suggestion 1", "suggestion 2", …]]
        list.iter().filter_map(|s| s.as_str().map(String::from)).collect()
    } else if let Some(list) = v.pointer("/data/items").and_then(|l| l.as_array()) {
        // Qwant : {"data": {"items": [{"value": "…"}]}}
        list.iter().filter_map(|i| i.get("value")?.as_str().map(String::from)).collect()
    } else {
        Vec::new()
    };
    items.into_iter().take(max).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats() {
        assert_eq!(super::parse(r#"["rus",["rust","russie"]]"#, 5), vec!["rust", "russie"]);
        assert_eq!(super::parse(r#"{"status":"success","data":{"items":[{"value":"rust"}]}}"#, 5), vec!["rust"]);
        assert!(super::parse("pas du json", 5).is_empty());
    }
}
