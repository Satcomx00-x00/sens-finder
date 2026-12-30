//! Détection automatique de la souris (modèle, DPI) et des réglages de pointeur de Windows.
//! Lecture seule.

use crate::i18n::tr;
use std::path::PathBuf;
use std::process::Command;

#[derive(Default, Clone)]
pub struct MouseInfo {
    pub name: Option<String>,
    pub dpi: Option<f64>,
    /// D'où vient la valeur de DPI, et avec quelle fiabilité.
    pub dpi_note: String,
    /// Vitesse du pointeur Windows (1 à 20, 10 = neutre).
    pub win_speed: Option<u32>,
    /// « Améliorer la précision du pointeur » (accélération Windows).
    pub win_accel: Option<bool>,
}

/// DPI d'usine des souris reconnues, utilisé quand le logiciel constructeur
/// indique que la vitesse du pointeur n'a pas été modifiée.
const FACTORY_DPI: [(&str, f64); 6] = [
    ("MX Master 3S", 1000.0),
    ("MX Master 3", 1000.0),
    ("MX Master 2S", 1000.0),
    ("MX Anywhere 3S", 1000.0),
    ("MX Anywhere 3", 1000.0),
    ("MX Vertical", 1000.0),
];

fn reg_value(key: &str, value: &str) -> Option<String> {
    let mut cmd = Command::new("reg");
    cmd.args(["query", key, "/v", value]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // pas de fenêtre de console
    }
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().find(|l| l.trim_start().starts_with(value))?;
    line.split_whitespace().last().map(|s| s.to_string())
}

/// Valeurs de `"clé": "valeur"` dans un texte JSON brut (la base de Logi Options+
/// est un fichier SQLite contenant du JSON : on le lit sans moteur SQL).
fn json_strings(text: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\":");
    let mut out = Vec::new();
    for part in text.split(needle.as_str()).skip(1) {
        if let Some(v) = part.trim_start().strip_prefix('"').and_then(|r| r.split('"').next()) {
            if !out.iter().any(|o| o == v) {
                out.push(v.to_string());
            }
        }
    }
    out
}

fn logi_options(info: &mut MouseInfo) {
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("LogiOptionsPlus")) else { return };
    let mut text = String::new();
    for f in ["settings.db", "settings.db-wal"] {
        if let Ok(b) = std::fs::read(dir.join(f)) {
            text.push_str(&String::from_utf8_lossy(&b));
        }
    }
    if text.is_empty() {
        return;
    }
    let names = json_strings(&text, "deviceName");
    let Some(name) = names
        .iter()
        .find(|n| FACTORY_DPI.iter().any(|(k, _)| n.contains(k)))
        .or_else(|| names.iter().find(|n| n.to_lowercase().contains("mouse") || n.starts_with("MX ") || n.starts_with("M")))
    else {
        return;
    };
    info.name = Some(name.clone());
    // dernier état connu du réglage « vitesse du pointeur »
    let custom = text.rsplit("\"pointerSpeed\":").next().filter(|_| text.contains("\"pointerSpeed\":")).map(|after| {
        let block: String = after.chars().take(160).collect();
        let active = block.split("\"active\":").nth(1).unwrap_or("").trim_start().to_string();
        !active.starts_with("{}") && active.chars().take(60).any(|c| c.is_ascii_digit())
    });
    let factory = FACTORY_DPI.iter().find(|(k, _)| name.contains(k)).map(|(_, d)| *d);
    match (factory, custom) {
        (Some(d), Some(false)) | (Some(d), None) => {
            info.dpi = Some(d);
            info.dpi_note = tr("valeur d'usine du modèle : la vitesse du pointeur n'est pas modifiée dans Logi Options+").into();
        }
        (_, Some(true)) => {
            info.dpi_note = tr(
                "vitesse du pointeur personnalisée dans Logi Options+ : DPI exact non déductible, utilisez la mesure à la règle",
            )
            .into();
        }
        (None, _) => info.dpi_note = tr("modèle sans DPI d'usine connu : utilisez la mesure à la règle").into(),
    }
}

pub fn detect() -> MouseInfo {
    let mut info = MouseInfo::default();
    logi_options(&mut info);
    if info.name.is_none() {
        info.dpi_note = tr("aucun logiciel de souris reconnu : saisissez le DPI ou mesurez-le à la règle").into();
    }
    let key = "HKCU\\Control Panel\\Mouse";
    info.win_speed = reg_value(key, "MouseSensitivity").and_then(|v| v.parse().ok());
    info.win_accel = reg_value(key, "MouseSpeed").and_then(|v| v.parse::<u32>().ok()).map(|v| v != 0);
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_strings() {
        let t = r#"{"deviceName": "MX Master 3S", "x": 1, "deviceName":"Actions Ring"}"#;
        assert_eq!(json_strings(t, "deviceName"), vec!["MX Master 3S", "Actions Ring"]);
    }

    /// Affiche ce qui est détecté sur cette machine (cargo test -- --nocapture detect_this_pc).
    #[test]
    fn detect_this_pc() {
        let m = detect();
        println!(
            "souris={:?} dpi={:?} ({}) windows: vitesse={:?} accel={:?}",
            m.name, m.dpi, m.dpi_note, m.win_speed, m.win_accel
        );
    }
}
