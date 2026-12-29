// Thèmes de l'interface : chaque thème est une palette de variables CSS (--c0 … --c5, --fg…),
// injectées dans toutes les pages de Lynxi (barre d'outils, menus, pages internes).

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

/// Couleurs « #rrggbb » → (r, g, b).
fn rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.trim().trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
    Some((c(0), c(2), c(4)))
}

pub fn valid_hex(hex: &str) -> bool {
    rgb(hex).is_some()
}

fn to_hsl((r, g, b): (f64, f64, f64)) -> (f64, f64, f64) {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < 1e-9 {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, s, l)
}

fn hsl_hex(h: f64, s: f64, l: f64) -> String {
    let f = |n: f64| {
        let k = (n + h * 12.0) % 12.0;
        let a = s * l.min(1.0 - l);
        let v = l - a * (-1.0f64).max((k - 3.0).min(9.0 - k).min(1.0));
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", f(0.0), f(8.0), f(4.0))
}

/// Palette d'un thème personnalisé, à partir d'une couleur (comme Opera GX).
/// Renvoie (clair ?, [c0, c0h, c1, c2, c3, c4, c5, fg, muted]).
fn custom_palette(hex: &str) -> (bool, [String; 9]) {
    let (h, s, l) = to_hsl(rgb(hex).unwrap_or((0.11, 0.11, 0.1)));
    let light = l > 0.6;
    let s = s.min(if light { 0.35 } else { 0.5 });
    let steps: [f64; 7] = if light { [0.86, 0.9, 0.96, 0.92, 0.85, 0.89, 0.76] } else { [0.08, 0.1, 0.125, 0.16, 0.19, 0.21, 0.27] };
    let c: Vec<String> = steps.iter().map(|&x| hsl_hex(h, s, x)).collect();
    let (fg, muted) = if light { (hsl_hex(h, 0.2, 0.12), hsl_hex(h, 0.1, 0.4)) } else { (hsl_hex(h, 0.15, 0.95), hsl_hex(h, 0.1, 0.68)) };
    (light, [c[0].clone(), c[1].clone(), c[2].clone(), c[3].clone(), c[4].clone(), c[5].clone(), c[6].clone(), fg, muted])
}

/// Palette du thème choisi.
fn palette(st: &Settings) -> (bool, [String; 9]) {
    if st.theme == "custom" && valid_hex(&st.theme_custom) {
        return custom_palette(&st.theme_custom);
    }
    let t = THEMES.iter().find(|t| t.0 == st.theme).unwrap_or(&THEMES[0]);
    (t.2, t.3.map(String::from))
}

pub fn themes() -> Vec<(&'static str, &'static str)> {
    let mut v: Vec<_> = THEMES.iter().map(|t| (t.0, t.1)).collect();
    v.push(("custom", "Personnalisé"));
    v
}

pub fn accents() -> Vec<(&'static str, &'static str, &'static str)> {
    ACCENTS.iter().map(|a| (a.0, a.1, a.2)).collect()
}

/// Couleur d'accent (version pour fond clair ou sombre), ou la couleur personnalisée.
pub fn accent_hex(st: &Settings, light: bool) -> String {
    if valid_hex(&st.accent_custom) {
        return st.accent_custom.clone();
    }
    let a = ACCENTS.iter().find(|a| a.0 == st.accent).unwrap_or(&ACCENTS[0]);
    (if light { a.3 } else { a.2 }).to_string()
}

pub fn is_light(st: &Settings) -> bool {
    palette(st).0
}

/// Couleur de fond principale du thème (pour l'arrière-plan des fenêtres).
pub fn background(st: &Settings) -> (u8, u8, u8) {
    let (r, g, b) = rgb(&palette(st).1[2]).unwrap_or((0.15, 0.15, 0.14));
    ((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

/// Polices proposées pour l'interface : (identifiant, nom, pile de polices).
pub const FONTS: &[(&str, &str, &str)] = &[
    ("system", "Système", ""),
    ("gaming", "Gaming", "Bahnschrift, \"Segoe UI Variable Display\", \"DIN Alternate\", sans-serif"),
    ("round", "Arrondie", "\"Segoe UI Variable Display\", Nunito, Quicksand, \"Segoe UI\", sans-serif"),
    ("mono", "Code", "\"Cascadia Code\", Consolas, \"DejaVu Sans Mono\", monospace"),
    ("serif", "Élégante", "Georgia, Cambria, \"DejaVu Serif\", serif"),
];

/// Fonds proposés pour la page Nouvel onglet : (identifiant, nom, CSS).
pub const WALLPAPERS: &[(&str, &str, &str)] = &[
    ("aurora", "Aurore", "radial-gradient(circle at 20% 20%, #2b6a6f 0, transparent 45%), radial-gradient(circle at 80% 30%, #5b3f8f 0, transparent 50%), linear-gradient(160deg, #0f1b2b, #10261f)"),
    ("sunset", "Coucher de soleil", "linear-gradient(160deg, #2a1236 0%, #7a2b4a 45%, #e0703c 85%, #f2a65a 100%)"),
    ("neon", "Néon", "radial-gradient(circle at 15% 85%, #ff2a6d 0, transparent 40%), radial-gradient(circle at 85% 15%, #05d9e8 0, transparent 40%), linear-gradient(135deg, #0d0221, #1a0b3d)"),
    ("forest", "Forêt", "linear-gradient(170deg, #0e2017 0%, #1f4030 55%, #3d6b45 100%)"),
    ("ocean", "Océan", "linear-gradient(180deg, #021b2e 0%, #05445e 55%, #189ab4 100%)"),
    ("lava", "Lave", "radial-gradient(circle at 50% 120%, #ff5e00 0, transparent 55%), linear-gradient(180deg, #140404, #3a0b06)"),
];

/// Script à placer en tête de chaque page : langue + thème + personnalisation.
pub fn head(settings: &Settings) -> String {
    let lang = crate::i18n::resolve(&settings.language);
    let (light, p) = palette(settings);
    let [c0, c0h, c1, c2, c3, c4, c5, fg, muted] = &p;
    let acc = accent_hex(settings, light);
    let fox = if light { "#e0590f" } else { "#ff7139" };
    // Texte sur l'accent : noir ou blanc selon sa clarté.
    let on = rgb(&acc).map(|(r, g, b)| if 0.299 * r + 0.587 * g + 0.114 * b > 0.55 { "#10100f" } else { "#ffffff" }).unwrap_or("#10100f");
    let vars = format!(
        "--c0:{c0};--c0h:{c0h};--c1:{c1};--c2:{c2};--c3:{c3};--c4:{c4};--c5:{c5};--fg:{fg};--muted:{muted};\
         --acc:{acc};--fox:{fox};--on-acc:{on};--priv:{priv_};--priv-ring:{ring};--miss:{miss};--miss-bg:{missbg};\
         --danger:{danger};--danger-h:{dangerh};--shadow:{shadow};color-scheme:{scheme}",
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
    // Style personnalisé : coins carrés, police de l'interface.
    let mut css = String::new();
    // Options qui dépendent de WebView2 ou de Windows : cachées sur Mac et Linux.
    if !cfg!(windows) {
        css.push_str(".win-only{display:none!important}");
    }
    if cfg!(target_os = "macos") {
        css.push_str(".no-mac{display:none!important}");
    }
    if settings.corners == "square" {
        css.push_str("*,*::before,*::after{border-radius:0!important}");
    }
    if let Some(f) = FONTS.iter().find(|f| f.0 == settings.ui_font && !f.2.is_empty()) {
        css.push_str(&format!("html,body,button,input,select,textarea{{font-family:{}!important}}", f.2));
    }
    let style = if css.is_empty() {
        String::new()
    } else {
        format!("{{const s=document.createElement('style');s.textContent={css:?};document.documentElement.appendChild(s);}}")
    };
    // Sons de l'interface (comme Opera GX), synthétisés : aucun fichier.
    let sounds = if settings.ui_sounds {
        format!("{SOUNDS}({});", settings.ui_volume.min(100) as f64 / 100.0)
    } else {
        String::new()
    };
    format!(
        "document.documentElement.style.cssText += {vars:?}; document.documentElement.dataset.theme = {:?}; {rtl}{style}{sounds}\n{}",
        if light { "light" } else { "dark" },
        crate::i18n::script(&lang)
    )
}

/// Petits sons de clic, de frappe et d'onglets (Web Audio).
const SOUNDS: &str = r#"((V)=>{let ctx;const play=(f,d,type,g,f2)=>{try{ctx=ctx||new AudioContext();const t=ctx.currentTime,o=ctx.createOscillator(),a=ctx.createGain();o.type=type||"sine";o.frequency.setValueAtTime(f,t);if(f2)o.frequency.exponentialRampToValueAtTime(f2,t+d);a.gain.setValueAtTime((g||.08)*V,t);a.gain.exponentialRampToValueAtTime(.0001,t+d);o.connect(a).connect(ctx.destination);o.start(t);o.stop(t+d+.02);}catch(e){}};
window.__rfSound={click:()=>play(1700,.045,"triangle",.07,900),key:()=>play(2400+Math.random()*500,.03,"square",.018),open:()=>{play(520,.12,"sine",.09,1040)},close:()=>{play(900,.12,"sine",.08,380)}};
addEventListener("pointerdown",e=>{if(e.target.closest&&e.target.closest("button,.tab,.it,[data-id],a,select,label.switch,.gchip"))window.__rfSound.click();},true);
addEventListener("keydown",e=>{if(e.key.length===1&&e.target.matches&&e.target.matches("input,textarea"))window.__rfSound.key();},true);})"#;
