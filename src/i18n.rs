//! Traductions. La clé est la phrase française du code ; `locales/strings.json` donne, pour
//! chaque clé, les versions [anglais, chinois, hindi, espagnol, arabe].

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

/// (code, nom affiché dans sa propre langue). L'indice 0 est la langue des clés.
pub const LANGS: [(&str, &str); 6] =
    [("fr", "Français"), ("en", "English"), ("zh", "中文"), ("hi", "हिन्दी"), ("es", "Español"), ("ar", "العربية")];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

fn table() -> &'static HashMap<String, [String; 5]> {
    static TABLE: OnceLock<HashMap<String, [String; 5]>> = OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(include_str!("../locales/strings.json")).unwrap_or_default())
}

pub fn index_of(code: &str) -> Option<usize> {
    LANGS.iter().position(|l| l.0 == code)
}

pub fn set(code: &str) {
    CURRENT.store(index_of(code).unwrap_or(0), Ordering::Relaxed);
}

/// Code de la langue affichée.
pub fn current() -> &'static str {
    LANGS[CURRENT.load(Ordering::Relaxed)].0
}

pub fn is_rtl() -> bool {
    LANGS[CURRENT.load(Ordering::Relaxed)].0 == "ar"
}

/// Langue de l'interface de Windows, ou anglais si elle n'est pas prise en charge.
pub fn system_language() -> &'static str {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    // SAFETY: fonction sans argument qui renvoie un identifiant de langue.
    match unsafe { GetUserDefaultUILanguage() } & 0x3FF {
        0x0C => "fr",
        0x04 => "zh",
        0x39 => "hi",
        0x0A => "es",
        0x01 => "ar",
        _ => "en",
    }
}

/// Traduction d'un texte connu seulement à l'exécution ; le texte lui-même s'il est absent.
pub fn tr_dyn(key: &str) -> String {
    let lang = CURRENT.load(Ordering::Relaxed);
    if lang == 0 {
        return key.to_string();
    }
    table().get(key).map_or_else(|| key.to_string(), |t| t[lang - 1].clone())
}

pub fn tr(key: &'static str) -> &'static str {
    let lang = CURRENT.load(Ordering::Relaxed);
    if lang == 0 {
        return key;
    }
    table().get(key).map_or(key, |t| t[lang - 1].as_str())
}

/// Traduction avec valeurs : `{0}`, `{1}`… sont remplacés (l'ordre peut changer d'une langue à l'autre).
pub fn trf(key: &'static str, args: &[String]) -> String {
    let mut out = tr(key).to_string();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), a);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<String> {
        let mut v: Vec<String> = (0..10).map(|i| format!("{{{i}}}")).filter(|p| s.contains(p.as_str())).collect();
        v.sort();
        v
    }

    /// Clés passées à `tr` et `trf` dans le code.
    fn used_keys() -> Vec<String> {
        let sources = [
            include_str!("ui/mod.rs"),
            include_str!("ui/charts.rs"),
            include_str!("ui/palette.rs"),
            include_str!("ui/widgets.rs"),
            include_str!("ui/pages/mod.rs"),
            include_str!("ui/pages/analysis.rs"),
            include_str!("ui/pages/crosshair.rs"),
            include_str!("ui/pages/dashboard.rs"),
            include_str!("ui/pages/games.rs"),
            include_str!("ui/pages/history.rs"),
            include_str!("ui/pages/settings.rs"),
            include_str!("ui/pages/test.rs"),
            include_str!("state.rs"),
            include_str!("update.rs"),
            include_str!("game.rs"),
            include_str!("games.rs"),
            include_str!("play.rs"),
            include_str!("system.rs"),
            include_str!("crosshair.rs"),
        ];
        let mut keys = Vec::new();
        for src in sources {
            for marker in ["tr(\"", "trf(\""] {
                let pieces: Vec<&str> = src.split(marker).collect();
                for (n, part) in pieces.iter().enumerate().skip(1) {
                    // `attr("…")` ou `push_str("…")` ne sont pas des appels de traduction
                    if pieces[n - 1].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let mut end = None;
                    let mut escaped = false;
                    for (i, c) in part.char_indices() {
                        match c {
                            _ if escaped => escaped = false,
                            '\\' => escaped = true,
                            '"' => {
                                end = Some(i);
                                break;
                            }
                            _ => {}
                        }
                    }
                    if let Some(k) = end.and_then(|e| serde_json::from_str::<String>(&format!("\"{}\"", &part[..e])).ok()) {
                        keys.push(k);
                    }
                }
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn every_string_is_translated() {
        let missing: Vec<String> = used_keys().into_iter().filter(|k| !table().contains_key(k)).collect();
        assert!(missing.is_empty(), "sans traduction : {missing:#?}");
        for (key, t) in table() {
            for (i, v) in t.iter().enumerate() {
                assert!(!v.trim().is_empty(), "{key} : traduction {} vide", LANGS[i + 1].0);
                assert_eq!(placeholders(key), placeholders(v), "{key} -> {v}");
            }
        }
    }
}
