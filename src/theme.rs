// Thèmes de l'interface : chaque thème est une palette de variables CSS (--c0 … --c5, --fg…),
// injectées dans toutes les pages de RustFox (barre d'outils, menus, pages internes).

use crate::store::Settings;

/// (identifiant, nom français, clair ?, couleurs c0, c0h, c1, c2, c3, c4, c5, fg, muted)
const THEMES: &[(&str, &str, bool, [&str; 9])] = &[
    ("warm", "Gris chaud", false, ["#1d1d1b", "#21211f", "#252523", "#2e2e2b", "#353532", "#3a3a36", "#45453f", "#f4f3ee", "#a8a69f"]),
    ("black", "Noir", false, ["#0b0b0c", "#111113", "#141416", "#1b1b1e", "#222226", "#26262a", "#333338", "#f2f2f3", "#9a9aa1"]),
    ("night", "Bleu nuit", false, ["#1c1b22", "#26252d", "#2b2a33", "#35343e", "#3a3944", "#42414d", "#52525e", "#fbfbfe", "#a9a9b3"]),
    ("light", "Clair", true, ["#e9e8e3", "#f0efea", "#f9f9f7", "#f0efeb", "#e4e2dc", "#ecebe6", "#cfcdc5", "#1d1d1b", "#6b6962"]),
];

/// (identifiant, nom français, couleur sur thème sombre, couleur sur thème clair)
const ACCENTS: &[(&str, &str, &str, &str)] = &[
    ("cyan", "Cyan", "#00ddff", "#0a78b8"),
    ("orange", "Orange", "#ff8a4c", "#d9560b"),
    ("green", "Vert", "#3ddc84", "#14874a"),
    ("purple", "Violet", "#b38cff", "#6d3fd6"),
    ("pink", "Rose", "#ff6fae", "#c8326f"),
];

pub fn themes() -> Vec<(&'static str, &'static str)> {
    THEMES.iter().map(|t| (t.0, t.1)).collect()
}

pub fn accents() -> Vec<(&'static str, &'static str, &'static str)> {
    ACCENTS.iter().map(|a| (a.0, a.1, a.2)).collect()
}

/// Couleur d'accent (version pour fond clair ou sombre).
pub fn accent_hex(accent: &str, light: bool) -> &'static str {
    let a = ACCENTS.iter().find(|a| a.0 == accent).unwrap_or(&ACCENTS[0]);
    if light { a.3 } else { a.2 }
}

pub fn is_light(theme: &str) -> bool {
    THEMES.iter().find(|t| t.0 == theme).map(|t| t.2).unwrap_or(false)
}

/// Couleur de fond principale du thème (pour l'arrière-plan des fenêtres).
pub fn background(theme: &str) -> (u8, u8, u8) {
    let t = THEMES.iter().find(|t| t.0 == theme).unwrap_or(&THEMES[0]);
    let hex = t.3[2].trim_start_matches('#');
    let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    (c(0), c(2), c(4))
}

/// Script à placer en tête de chaque page : langue + thème.
pub fn head(settings: &Settings) -> String {
    let lang = crate::i18n::resolve(&settings.language);
    let t = THEMES.iter().find(|t| t.0 == settings.theme).unwrap_or(&THEMES[0]);
    let a = ACCENTS.iter().find(|a| a.0 == settings.accent).unwrap_or(&ACCENTS[0]);
    let light = t.2;
    let [c0, c0h, c1, c2, c3, c4, c5, fg, muted] = t.3;
    let (acc, fox) = if light { (a.3, "#e0590f") } else { (a.2, "#ff7139") };
    let vars = format!(
        "--c0:{c0};--c0h:{c0h};--c1:{c1};--c2:{c2};--c3:{c3};--c4:{c4};--c5:{c5};--fg:{fg};--muted:{muted};\
         --acc:{acc};--fox:{fox};--on-acc:{on};--priv:{priv_};--priv-ring:{ring};--miss:{miss};--miss-bg:{missbg};\
         --danger:{danger};--danger-h:{dangerh};--shadow:{shadow};color-scheme:{scheme}",
        on = if light { "#ffffff" } else { "#10100f" },
        priv_ = if light { "#7c4dff" } else { "#a675ff" },
        ring = if light { "#cdbdf7" } else { "#4b3a70" },
        miss = if light { "#d93025" } else { "#ff6b6b" },
        missbg = if light { "#fde2e2" } else { "#3a1f24" },
        danger = if light { "#f6d7d4" } else { "#5c2a2a" },
        dangerh = if light { "#efc0bb" } else { "#7a3333" },
        shadow = if light { "rgba(0,0,0,.12)" } else { "rgba(0,0,0,.3)" },
        scheme = if light { "light" } else { "dark" },
    );
    let rtl = if lang == "ar" { "document.documentElement.dir = \"rtl\";" } else { "" };
    format!(
        "document.documentElement.style.cssText += {vars:?}; document.documentElement.dataset.theme = {:?}; {rtl}\n{}",
        if light { "light" } else { "dark" },
        crate::i18n::script(&lang)
    )
}
