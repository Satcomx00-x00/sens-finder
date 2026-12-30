#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Code de calcul indicé et messages peu fréquents : ces deux avis de style ne s'appliquent pas.
#![allow(clippy::needless_range_loop, clippy::large_enum_variant, clippy::type_complexity)]

mod count360;
mod crosshair;
mod game;
mod games;
mod i18n;
mod optimizer;
mod play;
mod state;
mod system;
mod textimg;
mod ui;
mod update;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    log_crashes();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    // modes auxiliaires, lancés par l'interface dans un processus séparé
    if has("--count360") {
        count360::run();
    } else if has("--play") {
        let _ = play::run_play();
    } else if let Some(i) = args.iter().position(|a| a == "--calib") {
        let cm = args.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(10.0);
        let lang = args.get(i + 2).map_or("en", String::as_str);
        let _ = play::run_calib(cm, lang);
    } else {
        ui::run();
    }
}

/// Note chaque arrêt inattendu dans `crash.log`, à côté des données.
fn log_crashes() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = state::data_path().with_file_name("crash.log");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            use std::io::Write;
            let _ = writeln!(f, "sens-finder {} : {info}", env!("CARGO_PKG_VERSION"));
        }
        previous(info);
    }));
}
