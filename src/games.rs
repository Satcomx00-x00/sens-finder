//! Détection des jeux de tir installés et import de leurs réglages de visée
//! (sensibilité, visée dans la mire, accélération, champ de vision) depuis
//! leurs fichiers de configuration. Lecture seule : rien n'est modifié.

use crate::i18n::{tr, trf};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Section {
    pub title: &'static str,
    pub items: Vec<(String, String)>,
}

pub struct GameReport {
    pub name: String,
    /// Le jeu est présent dans une bibliothèque Steam de ce PC.
    pub installed: bool,
    pub files: Vec<String>,
    pub sections: Vec<Section>,
    pub notes: Vec<String>,
    /// Degrés de rotation par count de souris en visée libre, quand la formule du jeu est connue.
    pub deg_per_count: Option<f64>,
    /// Valeur numérique du réglage de visée libre (et de visée dans la mire), pour convertir
    /// une recommandation quand le joueur a mesuré lui-même sa distance pour 360°.
    pub hip_value: Option<f64>,
    pub ads_value: Option<f64>,
    /// Date de dernière modification des fichiers de réglages (secondes Unix) : le jeu joué le plus récemment.
    pub modified: u64,
    /// Champ de vision horizontal en degrés, quand il est déductible.
    pub hfov: Option<f64>,
    /// Le format du fichier a été contrôlé sur une vraie installation.
    pub verified: bool,
}

#[derive(Default)]
pub struct Scan {
    pub libraries: Vec<String>,
    pub games: Vec<GameReport>,
    /// Jeux Steam installés pour lesquels aucun import n'existe.
    pub others: Vec<String>,
}

const H_HIP: &str = "Visée libre";
const H_ADS: &str = "Visée dans la mire / zoom";
const H_ACC: &str = "Accélération et lissage";
const H_FOV: &str = "Champ de vision";
const H_VEH: &str = "Véhicules";

// ---------- utilitaires fichiers ----------

fn read(p: &Path) -> Option<String> {
    fs::read(p).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn ls(p: &Path) -> Vec<PathBuf> {
    fs::read_dir(p).map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).collect()).unwrap_or_default()
}

fn mtime(p: &Path) -> SystemTime {
    fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

fn newest(mut v: Vec<PathBuf>) -> Vec<PathBuf> {
    v.sort_by_key(|p| std::cmp::Reverse(mtime(p)));
    v
}

fn fname(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn show(p: &Path) -> String {
    p.display().to_string()
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

/// Dossiers « Documents » possibles (classique et redirigé vers OneDrive).
fn doc_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(home) = env_dir("USERPROFILE") {
        v.push(home.join("Documents"));
        v.push(home.join("OneDrive").join("Documents"));
    }
    v.retain(|p| p.is_dir());
    v
}

// ---------- utilitaires de lecture de valeurs ----------

/// `clé=valeur;` (Arma, DayZ)
fn eq_val(t: &str, key: &str) -> Option<String> {
    t.lines().find_map(|l| {
        let r = l.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?;
        Some(r.trim().trim_end_matches(';').trim_matches('"').to_string())
    })
}

/// `clé valeur` (Frostbite, Enfusion)
fn sp_val(t: &str, key: &str) -> Option<String> {
    t.lines().find_map(|l| {
        let r = l.trim().strip_prefix(key)?;
        r.starts_with(char::is_whitespace).then(|| r.trim().trim_matches('"').to_string())
    })
}

/// `clé:r=valeur` (War Thunder)
fn blk_val(t: &str, key: &str) -> Option<String> {
    t.lines().find_map(|l| {
        let r = l.trim().strip_prefix(key)?.strip_prefix(':')?;
        Some(r.split_once('=')?.1.trim().trim_matches('"').to_string())
    })
}

/// `"clé"  "valeur"` (Source 2)
fn q_val(t: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    t.lines().find_map(|l| {
        let r = l.trim().strip_prefix(needle.as_str())?;
        let r = r.trim().strip_prefix('"')?;
        Some(r.split('"').next()?.to_string())
    })
}

/// `[seta] clé "valeur"` (moteurs id Tech / Source 1)
fn cvar_val(t: &str, key: &str) -> Option<String> {
    t.lines().find_map(|l| {
        let mut tok = l.split_whitespace();
        let mut first = tok.next()?;
        if first == "seta" || first == "set" {
            first = tok.next()?;
        }
        (first.trim_matches('"') == key).then(|| tok.next().map(|v| v.trim_matches('"').to_string()))?
    })
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse().ok()
}

fn fmt(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn on_off(s: &str) -> String {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "yes" | "true" => tr("activé").into(),
        "0" | "no" | "false" => tr("désactivé").into(),
        o => o.to_string(),
    }
}

fn hfov_from_vertical(v_deg: f64, aspect: f64) -> f64 {
    2.0 * ((v_deg.to_radians() / 2.0).tan() * aspect).atan().to_degrees()
}

/// Regroupe des couples (libellé, valeur) en sections, en ignorant les valeurs absentes.
#[derive(Default)]
struct Builder {
    sections: Vec<Section>,
}

impl Builder {
    fn add(&mut self, title: &'static str, label: &str, value: Option<String>) {
        let Some(value) = value else { return };
        match self.sections.iter_mut().find(|s| s.title == title) {
            Some(s) => s.items.push((label.to_string(), value)),
            None => self.sections.push(Section { title, items: vec![(label.to_string(), value)] }),
        }
    }
}

// ---------- Steam ----------

struct SteamGame {
    appid: u64,
    name: String,
}

fn steam_libraries() -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    let push = |p: PathBuf, libs: &mut Vec<PathBuf>| {
        if p.join("steamapps").is_dir() {
            let key = show(&p).to_lowercase();
            if !libs.iter().any(|l| show(l).to_lowercase() == key) {
                libs.push(p);
            }
        }
    };
    for letter in b'A'..=b'Z' {
        let root = PathBuf::from(format!("{}:\\", letter as char));
        if !root.is_dir() {
            continue;
        }
        for sub in [
            "Program Files (x86)\\Steam",
            "Program Files\\Steam",
            "Steam",
            "SteamLibrary",
            "Games\\Steam",
            "Games\\SteamLibrary",
            "Jeux\\Steam",
            "Jeux\\SteamLibrary",
        ] {
            push(root.join(sub), &mut libs);
        }
    }
    // bibliothèques déclarées par Steam à des emplacements inhabituels
    for lib in libs.clone() {
        if let Some(t) = read(&lib.join("steamapps").join("libraryfolders.vdf")) {
            for line in t.lines() {
                if let Some(p) = q_val(line, "path") {
                    push(PathBuf::from(p.replace("\\\\", "\\")), &mut libs);
                }
            }
        }
    }
    libs
}

fn steam_games(libs: &[PathBuf]) -> Vec<SteamGame> {
    let mut games: Vec<SteamGame> = Vec::new();
    for lib in libs {
        for f in ls(&lib.join("steamapps")) {
            let n = fname(&f);
            if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) {
                continue;
            }
            let Some(t) = read(&f) else { continue };
            let (Some(id), Some(name)) = (q_val(&t, "appid").and_then(|s| s.parse().ok()), q_val(&t, "name")) else { continue };
            if !games.iter().any(|g| g.appid == id) {
                games.push(SteamGame { appid: id, name });
            }
        }
    }
    games
}

// ---------- jeux ----------

fn arma3(docs: &[PathBuf]) -> Option<GameReport> {
    let mut profiles = Vec::new();
    for d in docs {
        profiles.extend(ls(&d.join("Arma 3")));
        for sub in ls(&d.join("Arma 3 - Other Profiles")) {
            profiles.extend(ls(&sub));
        }
    }
    profiles.retain(|p| {
        let n = fname(p);
        n.ends_with(".Arma3Profile") && !n.contains(".vars.") && !n.contains(".3den.")
    });
    let profiles = newest(profiles);
    let texts: Vec<(PathBuf, String)> = profiles.iter().filter_map(|p| read(p).map(|t| (p.clone(), t))).collect();
    // le profil le plus récent qui a réellement des réglages de souris enregistrés
    let (path, t) = texts.iter().find(|(_, t)| eq_val(t, "mouseSensitivityX").is_some()).or(texts.first())?;
    let mut b = Builder::default();
    let mut notes = Vec::new();
    b.add(H_HIP, tr("Sensibilité horizontale (mouseSensitivityX)"), eq_val(t, "mouseSensitivityX"));
    b.add(H_HIP, tr("Sensibilité verticale (mouseSensitivityY)"), eq_val(t, "mouseSensitivityY"));
    b.add(H_HIP, tr("Souris inversée (revMouse)"), eq_val(t, "revMouse").map(|v| on_off(&v)));
    b.add(H_HIP, tr("Zone flottante de visée (floatingZoneArea)"), eq_val(t, "floatingZoneArea"));
    b.add(H_ACC, tr("Accélération souris (mouseAcceleration)"), eq_val(t, "mouseAcceleration").map(|v| on_off(&v)));
    b.add(H_ACC, tr("Lissage souris (mouseSmoothing)"), eq_val(t, "mouseSmoothing"));
    if eq_val(t, "mouseSensitivityX").is_none() {
        notes.push(tr("Ce profil n'a pas de sensibilité enregistrée : le jeu utilise ses valeurs par défaut.").into());
    }
    let mut hfov = None;
    if let (Some(top), Some(left)) = (eq_val(t, "fovTop").and_then(|v| num(&v)), eq_val(t, "fovLeft").and_then(|v| num(&v))) {
        let (v, h) = (2.0 * top.atan().to_degrees(), 2.0 * left.atan().to_degrees());
        b.add(H_FOV, tr("fovTop / fovLeft"), Some(format!("{} / {}", fmt(top), fmt(left))));
        b.add(H_FOV, tr("Équivalent"), Some(trf("{0}° vertical, {1}° horizontal", &[format!("{:.1}", v), format!("{:.1}", h)])));
        hfov = Some(h);
    }
    notes.push(tr("Arma 3 n'a pas de réglage de sensibilité séparé pour la visée dans la mire ou les optiques.").into());
    let others: Vec<String> = texts.iter().filter(|(p, _)| p != path).map(|(p, _)| fname(p)).collect();
    if !others.is_empty() {
        notes.push(trf("Autres profils trouvés : {0}", &[(others.join(", ")).to_string()]));
    }
    Some(GameReport {
        name: "Arma 3".into(),
        installed: false,
        files: vec![show(path)],
        sections: b.sections,
        notes,
        deg_per_count: None,
        hip_value: eq_val(t, "mouseSensitivityX").and_then(|v| num(&v)),
        ads_value: None,
        modified: 0,
        hfov,
        verified: true,
    })
}

fn dayz(docs: &[PathBuf]) -> Option<GameReport> {
    let dir = docs.iter().map(|d| d.join("DayZ")).find(|d| d.is_dir())?;
    let all = newest(ls(&dir));
    let pick = |suffix: &str| all.iter().find(|p| fname(p).ends_with(suffix)).cloned();
    let (settings, preset, core) = (pick("_settings.DayZProfile"), pick("dayz_preset_User.xml"), pick(".core.xml"));
    if settings.is_none() && preset.is_none() {
        return None;
    }
    let mut b = Builder::default();
    let mut files = Vec::new();
    let mut hfov = None;
    if let Some(t) = preset.as_ref().and_then(|p| read(p)) {
        files.push(show(preset.as_ref().unwrap()));
        // bloc <controller name="PCMouse"> ... </controller>
        if let Some(mouse) = t.split("<controller name=\"PCMouse\">").nth(1).and_then(|s| s.split("</controller>").next()) {
            let attr = |tag: &str, name: &str| {
                let needle = format!("<{tag} name=\"{name}\" value=\"");
                mouse.split(needle.as_str()).nth(1).and_then(|s| s.split('"').next()).and_then(num).map(fmt)
            };
            b.add(H_HIP, tr("Sensibilité horizontale (horz)"), attr("sensitivity", "horz"));
            b.add(H_HIP, tr("Sensibilité verticale (vert)"), attr("sensitivity", "vert"));
            b.add(H_ACC, tr("Courbe de réponse (curv, 1 = linéaire)"), attr("sensitivity", "curv"));
            b.add(H_ACC, tr("Zone morte (deadzone)"), attr("limit", "deadzone"));
        }
    }
    if let Some(t) = core.as_ref().and_then(|p| read(p)) {
        let inv = t.split("name=\"InvertYAxis\" value=\"").nth(1).and_then(|s| s.split('"').next()).map(on_off);
        b.add(H_HIP, tr("Axe Y inversé"), inv);
    }
    if let Some(t) = settings.as_ref().and_then(|p| read(p)) {
        files.push(show(settings.as_ref().unwrap()));
        b.add(H_ACC, tr("Lissage souris (mouseSmoothing)"), eq_val(&t, "mouseSmoothing"));
        if let Some(rad) = eq_val(&t, "fov").and_then(|v| num(&v)) {
            let v = rad.to_degrees();
            let cfg = read(&dir.join("DayZ.cfg")).unwrap_or_default();
            let aspect =
                match (eq_val(&cfg, "WindowWidth").and_then(|v| num(&v)), eq_val(&cfg, "WindowHeight").and_then(|v| num(&v))) {
                    (Some(w), Some(h)) if h > 0.0 => w / h,
                    _ => 16.0 / 9.0,
                };
            let h = hfov_from_vertical(v, aspect);
            b.add(H_FOV, tr("fov (radians, vertical)"), Some(fmt(rad)));
            b.add(
                H_FOV,
                tr("Équivalent"),
                Some(trf("{0}° vertical, {1}° horizontal", &[format!("{:.1}", v), format!("{:.1}", h)])),
            );
            hfov = Some(h);
        }
    }
    Some(GameReport {
        name: "DayZ".into(),
        installed: false,
        files,
        sections: b.sections,
        notes: vec![tr("DayZ n'a pas de réglage de sensibilité séparé pour la visée dans la mire.").into()],
        deg_per_count: None,
        hip_value: None,
        ads_value: None,
        modified: 0,
        hfov,
        verified: true,
    })
}

fn war_thunder(docs: &[PathBuf]) -> Option<GameReport> {
    let mut cands = Vec::new();
    for d in docs {
        let saves = d.join("My Games").join("WarThunder").join("Saves");
        for user in ls(&saves) {
            cands.push(user.join("production").join("machine.blk"));
        }
    }
    cands.retain(|p| p.is_file());
    let path = newest(cands).into_iter().next()?;
    let t = read(&path)?;
    let mut b = Builder::default();
    b.add(H_HIP, tr("Visée à la souris, avions (mouseSens)"), blk_val(&t, "mouseSens"));
    b.add(H_HIP, tr("Visée à la souris, chars et navires (mouseAimSens)"), blk_val(&t, "mouseAimSens"));
    b.add(H_HIP, tr("Infanterie (humanMouseSens)"), blk_val(&t, "humanMouseSens"));
    b.add(H_ADS, tr("Sensibilité en zoom (zoomSens)"), blk_val(&t, "zoomSens"));
    b.add(H_ADS, tr("Vue tireur (gunnerViewSens)"), blk_val(&t, "gunnerViewSens"));
    b.add(H_ADS, tr("Vue tireur en zoom (gunnerViewZoomSens)"), blk_val(&t, "gunnerViewZoomSens"));
    b.add(H_ADS, tr("Missile guidé, hélicoptère (atgmAimSensHelicopter)"), blk_val(&t, "atgmAimSensHelicopter"));
    b.add(H_ADS, tr("Missile guidé en zoom (atgmAimZoomSensHelicopter)"), blk_val(&t, "atgmAimZoomSensHelicopter"));
    b.add(H_ACC, tr("Lissage souris (mouseSmooth)"), blk_val(&t, "mouseSmooth").map(|v| on_off(&v)));
    b.add(H_ACC, tr("Souris en mode joystick (mouseJoystick)"), blk_val(&t, "mouseJoystick").map(|v| on_off(&v)));
    Some(GameReport {
        name: "War Thunder".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: vec![tr("Les libellés entre parenthèses sont les noms internes du fichier ; la correspondance exacte avec les curseurs du menu reste à confirmer en jeu.").into()],
        deg_per_count: None,
        hip_value: None,
        ads_value: None,
        modified: 0,
        hfov: None,
        verified: true,
    })
}

fn battlefield6(docs: &[PathBuf]) -> Option<GameReport> {
    let mut cands = Vec::new();
    for d in docs {
        for platform in ls(&d.join("Battlefield 6").join("settings")) {
            cands.push(platform.join("PROFSAVE_profile"));
        }
    }
    cands.retain(|p| p.is_file());
    let path = newest(cands).into_iter().next()?;
    let t = read(&path)?;
    let g = |k: &str| sp_val(&t, &format!("GstInput.{k}")).and_then(|v| num(&v)).map(fmt);
    let flag = |k: &str| sp_val(&t, &format!("GstInput.{k}")).map(|v| on_off(&v));
    let mut b = Builder::default();
    b.add(H_HIP, tr("Sensibilité souris (MouseSensitivity)"), g("MouseSensitivity"));
    b.add(H_HIP, tr("Ratio vertical (VerticalSoldierMouseRatio)"), g("VerticalSoldierMouseRatio"));
    b.add(H_HIP, tr("Entrée souris brute (MouseRawInput)"), flag("MouseRawInput"));
    b.add(H_ADS, tr("Visée uniforme (UniformSoldierAiming)"), flag("UniformSoldierAiming"));
    b.add(H_ADS, tr("Coefficient de visée uniforme"), g("UniformSoldierAimingCoefficient"));
    b.add(H_ADS, tr("Sensibilité zoom, tous viseurs (SoldierZoomSensitivityAll)"), g("SoldierZoomSensitivityAll"));
    b.add(H_ADS, tr("Ratio vertical en zoom"), g("VerticalSoldierMouseZoomRatio"));
    // sensibilités par grossissement : on ne détaille que celles qui s'écartent de 1
    let mut per_zoom = Vec::new();
    let mut all_default = true;
    for l in t.lines() {
        if let Some(rest) = l.trim().strip_prefix("GstInput.SoldierZoomSensitivity") {
            let mut it = rest.split_whitespace();
            if let (Some(tag), Some(v)) = (it.next(), it.next().and_then(num)) {
                if tag.contains('x') {
                    per_zoom.push(());
                    if (v - 1.0).abs() > 1e-6 {
                        all_default = false;
                        b.add(H_ADS, &format!("Zoom {}", tag.replace("x", ",")), Some(fmt(v)));
                    }
                }
            }
        }
    }
    if !per_zoom.is_empty() && all_default {
        b.add(H_ADS, tr("Sensibilité par grossissement (1x à 10x)"), Some(tr("toutes à 1").into()));
    }
    b.add(H_VEH, tr("Sensibilité souris véhicules (MouseSensitivityVehicle)"), g("MouseSensitivityVehicle"));
    b.add(H_VEH, tr("Visée uniforme véhicules"), flag("UniformVehicleAiming"));
    b.add(H_VEH, tr("Coefficient véhicules"), g("UniformVehicleAimingCoefficient"));
    let r = |k: &str| sp_val(&t, &format!("GstRender.{k}")).and_then(|v| num(&v));
    let mut hfov = None;
    if let Some(v) = r("FieldOfViewVertical") {
        let aspect = match (r("ResolutionWidth"), r("ResolutionHeight")) {
            (Some(w), Some(h)) if h > 0.0 => w / h,
            _ => 16.0 / 9.0,
        };
        let h = hfov_from_vertical(v, aspect);
        b.add(
            H_FOV,
            tr("FOV vertical (FieldOfViewVertical)"),
            Some(trf("{0}°, soit {1}° horizontal", &[format!("{:.0}", v), format!("{:.1}", h)])),
        );
        hfov = Some(h);
    }
    b.add(H_FOV, tr("FOV vertical véhicules"), r("FieldOfViewVerticalVehicle").map(|v| format!("{v:.0}°")));
    b.add(H_FOV, tr("Échelle du FOV dans la mire (FieldOfViewScaleADS)"), r("FieldOfViewScaleADS").map(|v| on_off(&fmt(v))));
    Some(GameReport {
        name: "Battlefield 6".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: Vec::new(),
        deg_per_count: None,
        hip_value: None,
        ads_value: None,
        modified: 0,
        hfov,
        verified: true,
    })
}

fn reforger(docs: &[PathBuf]) -> Option<GameReport> {
    let mut cands = Vec::new();
    for d in docs {
        for user in ls(&d.join("My Games").join("ArmaReforger").join("profile").join(".save")) {
            cands.push(user.join("settings").join("ReforgerGameSettings.conf"));
        }
    }
    cands.retain(|p| p.is_file());
    let path = newest(cands).into_iter().next()?;
    let t = read(&path)?;
    let mut b = Builder::default();
    let mut notes = Vec::new();
    // bloc SCR_AimSensitivitySettings { ... } : absent ou vide tant que les valeurs par défaut sont utilisées
    let block: Vec<&str> =
        t.lines().skip_while(|l| !l.contains("SCR_AimSensitivitySettings")).skip(1).take_while(|l| l.trim() != "}").collect();
    for l in &block {
        if let Some((k, v)) = l.trim().split_once(char::is_whitespace) {
            let title = if k.to_lowercase().contains("ads") || k.to_lowercase().contains("aim") { H_ADS } else { H_HIP };
            b.add(title, k, Some(v.trim().to_string()));
        }
    }
    if block.is_empty() {
        notes.push(tr("Aucune sensibilité enregistrée : le jeu utilise ses valeurs par défaut.").into());
    }
    let mut hfov = None;
    if let Some(v) = sp_val(&t, "m_fFirstPersonFOV").and_then(|v| num(&v)) {
        b.add(H_FOV, tr("FOV première personne (m_fFirstPersonFOV)"), Some(format!("{v:.0}°")));
        hfov = Some(v);
    }
    b.add(H_FOV, tr("FOV troisième personne"), sp_val(&t, "m_fThirdPersonFOV").map(|v| format!("{v}°")));
    b.add(H_FOV, tr("FOV véhicule"), sp_val(&t, "m_fVehicleFOV").map(|v| format!("{v}°")));
    b.add(H_ADS, tr("Zoom de concentration dans la mire (m_fFocusInADS)"), sp_val(&t, "m_fFocusInADS"));
    Some(GameReport {
        name: "Arma Reforger".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes,
        deg_per_count: None,
        hip_value: None,
        ads_value: None,
        modified: 0,
        hfov,
        verified: true,
    })
}

fn cs2(libs: &[PathBuf]) -> Option<GameReport> {
    let mut cands = Vec::new();
    for lib in libs {
        for user in ls(&lib.join("userdata")) {
            cands.push(user.join("730").join("local").join("cfg").join("cs2_user_convars_0_slot0.vcfg"));
        }
    }
    cands.retain(|p| p.is_file());
    let path = newest(cands).into_iter().next()?;
    let t = read(&path)?;
    let sens = q_val(&t, "sensitivity").and_then(|v| num(&v));
    let yaw = q_val(&t, "m_yaw").and_then(|v| num(&v)).unwrap_or(0.022);
    let mut b = Builder::default();
    b.add(H_HIP, tr("Sensibilité (sensitivity)"), sens.map(fmt));
    b.add(
        H_HIP,
        tr("m_yaw / m_pitch"),
        Some(format!("{} / {}", fmt(yaw), q_val(&t, "m_pitch").unwrap_or_else(|| "0.022".into()))),
    );
    b.add(H_ADS, tr("Ratio de sensibilité en zoom (zoom_sensitivity_ratio)"), q_val(&t, "zoom_sensitivity_ratio"));
    b.add(H_FOV, "FOV", Some(tr("fixe : 90° en 4:3, soit 106,3° horizontal en 16:9").into()));
    Some(GameReport {
        name: "Counter-Strike 2".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: vec![tr("CS2 n'a pas d'accélération souris.").into()],
        deg_per_count: sens.map(|s| s * yaw),
        hip_value: sens,
        ads_value: None,
        modified: 0,
        hfov: Some(106.26),
        verified: true,
    })
}

fn apex() -> Option<GameReport> {
    let dir = env_dir("USERPROFILE")?.join("Saved Games").join("Respawn").join("Apex");
    let path = dir.join("local").join("settings.cfg");
    let t = read(&path)?;
    let sens = cvar_val(&t, "mouse_sensitivity").and_then(|v| num(&v));
    let mut b = Builder::default();
    b.add(H_HIP, tr("Sensibilité (mouse_sensitivity)"), sens.map(fmt));
    b.add(H_ACC, tr("Accélération souris (m_acceleration)"), cvar_val(&t, "m_acceleration").map(|v| on_off(&v)));
    b.add(
        H_ADS,
        tr("Sensibilité par lunette (mouse_use_per_scope_sensitivity_scalars)"),
        cvar_val(&t, "mouse_use_per_scope_sensitivity_scalars").map(|v| on_off(&v)),
    );
    for i in 0..8 {
        b.add(
            H_ADS,
            &trf("Multiplicateur dans la mire, lunette {0}", &[(i).to_string()]),
            cvar_val(&t, &format!("mouse_zoomed_sensitivity_scalar_{i}")),
        );
    }
    let mut files = vec![show(&path)];
    let mut hfov = None;
    let profile = dir.join("profile").join("profile.cfg");
    if let Some(scale) = read(&profile).and_then(|p| cvar_val(&p, "cl_fovScale")).and_then(|v| num(&v)) {
        files.push(show(&profile));
        b.add(
            H_FOV,
            tr("Échelle du FOV (cl_fovScale)"),
            Some(trf("{0}, soit un FOV réglé à {1}", &[(fmt(scale)).to_string(), format!("{:.0}", 70.0 * scale)])),
        );
        // le réglage du jeu est un FOV horizontal en 4:3
        hfov = Some(2.0 * (((70.0 * scale).to_radians() / 2.0).tan() * (16.0 / 9.0) / (4.0 / 3.0)).atan().to_degrees());
    }
    Some(GameReport {
        name: "Apex Legends".into(),
        installed: false,
        files,
        sections: b.sections,
        notes: Vec::new(),
        deg_per_count: sens.map(|s| s * 0.022),
        hip_value: sens,
        ads_value: None,
        modified: 0,
        hfov,
        verified: false,
    })
}

fn valorant() -> Option<GameReport> {
    let base = env_dir("LOCALAPPDATA")?.join("VALORANT").join("Saved").join("Config");
    let cands: Vec<PathBuf> =
        ls(&base).into_iter().map(|u| u.join("Windows").join("RiotUserSettings.ini")).filter(|p| p.is_file()).collect();
    let path = newest(cands).into_iter().next()?;
    let t = read(&path)?;
    let mut b = Builder::default();
    let mut sens = None;
    for l in t.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let Some(name) = k.trim().strip_prefix("EAresFloatSettingName::") else { continue };
        if !name.contains("Sensitivity") || name.contains("Gamepad") {
            continue;
        }
        if name == "MouseSensitivity" {
            sens = num(v);
        }
        let title = if name == "MouseSensitivity" { H_HIP } else { H_ADS };
        b.add(title, name, Some(v.trim().to_string()));
    }
    Some(GameReport {
        name: "Valorant".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: vec![tr("Valorant n'enregistre que les valeurs modifiées : un réglage absent est à sa valeur par défaut. FOV fixe : 103° horizontal.").into()],
        deg_per_count: sens.map(|s| s * 0.07),
        hip_value: sens,
        ads_value: None,
        modified: 0,
        hfov: Some(103.0),
        verified: false,
    })
}

fn black_ops2(libs: &[PathBuf]) -> Option<GameReport> {
    let mut cands = Vec::new();
    for lib in libs {
        cands.extend(ls(&lib.join("steamapps").join("common").join("Call of Duty Black Ops II").join("players")));
        for user in ls(&lib.join("userdata")) {
            let base = user.join("202970");
            cands.extend(ls(&base.join("local")));
            cands.extend(ls(&base.join("remote")));
        }
    }
    cands.retain(|p| p.is_file() && fname(p).ends_with(".cfg"));
    let (path, t) =
        newest(cands).into_iter().filter_map(|p| read(&p).map(|t| (p, t))).find(|(_, t)| cvar_val(t, "sensitivity").is_some())?;
    let sens = cvar_val(&t, "sensitivity").and_then(|v| num(&v));
    let mut b = Builder::default();
    b.add(H_HIP, tr("Sensibilité (sensitivity)"), sens.map(fmt));
    b.add(H_ACC, tr("Accélération souris (cl_mouseAccel)"), cvar_val(&t, "cl_mouseAccel"));
    b.add(H_ACC, tr("Filtrage souris (m_filter)"), cvar_val(&t, "m_filter").map(|v| on_off(&v)));
    b.add(H_FOV, tr("FOV (cg_fov, base 4:3)"), cvar_val(&t, "cg_fov"));
    Some(GameReport {
        name: "Call of Duty: Black Ops II".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: Vec::new(),
        deg_per_count: sens.map(|s| s * 0.022),
        hip_value: sens,
        ads_value: None,
        modified: 0,
        hfov: None,
        verified: false,
    })
}

fn rob_run() -> Option<GameReport> {
    let dir = env_dir("USERPROFILE")?.join("AppData").join("LocalLow").join("Kefir").join("ROB RUN").join("settings");
    let cands: Vec<PathBuf> =
        ls(&dir).into_iter().filter(|p| fname(p).starts_with("settings_") && fname(p).ends_with(".dat")).collect();
    let path = newest(cands).into_iter().next()?;
    let json: serde_json::Value = serde_json::from_str(&read(&path)?).ok()?;
    let n = |k: &str| json.get(k).and_then(|v| v.as_f64()).map(|v| fmt((v * 1000.0).round() / 1000.0));
    let flag = |k: &str| {
        json.get(k).and_then(|v| v.as_bool()).map(|v| if v { tr("maintenir").to_string() } else { tr("basculer").to_string() })
    };
    let mut b = Builder::default();
    // la faute de frappe « sensinivity » est celle du fichier du jeu
    b.add(H_HIP, tr("Sensibilité (sensinivity_volume)"), n("sensinivity_volume"));
    b.add(H_HIP, tr("Multiplicateur horizontal"), n("sensitivity_horizontal_multiplier"));
    b.add(H_HIP, tr("Multiplicateur vertical"), n("sensitivity_vertical_multiplier"));
    b.add(H_ADS, tr("Sensibilité en visée (sensinivity_volume_aim)"), n("sensinivity_volume_aim"));
    b.add(H_ADS, tr("Multiplicateur horizontal en visée"), n("sensitivity_ads_horizontal_multiplier"));
    b.add(H_ADS, tr("Multiplicateur vertical en visée"), n("sensitivity_ads_vertical_multiplier"));
    b.add(H_ADS, tr("Mode de visée (hold_aim)"), flag("hold_aim"));
    Some(GameReport {
        name: "ROB RUN".into(),
        installed: false,
        files: vec![show(&path)],
        sections: b.sections,
        notes: vec![tr("Le fichier ne contient ni réglage de champ de vision ni réglage d'accélération souris.").into()],
        deg_per_count: None,
        hip_value: json.get("sensinivity_volume").and_then(|v| v.as_f64()),
        ads_value: json.get("sensinivity_volume_aim").and_then(|v| v.as_f64()),
        modified: 0,
        hfov: None,
        verified: true,
    })
}

// ---------- écriture d'un nouveau réglage ----------

pub struct Change {
    pub label: String,
    pub old: String,
    pub new: String,
}

/// Jeux dont le fichier de réglages peut être modifié : (nom, exécutables à fermer avant).
const WRITABLE: [(&str, &[&str]); 3] =
    [("ROB RUN", &["ROB RUN.exe"]), ("Arma 3", &["arma3_x64.exe", "arma3.exe"]), ("Counter-Strike 2", &["cs2.exe"])];

pub fn can_apply(g: &GameReport) -> bool {
    g.verified && g.hip_value.is_some() && !g.files.is_empty() && WRITABLE.iter().any(|(n, _)| *n == g.name)
}

/// Le jeu tourne-t-il ? (il réécrirait son fichier en quittant)
pub fn running(g: &GameReport) -> bool {
    let Some((_, exes)) = WRITABLE.iter().find(|(n, _)| *n == g.name) else { return false };
    exes.iter().any(|exe| {
        let mut cmd = std::process::Command::new("tasklist");
        cmd.args(["/NH", "/FI", &format!("IMAGENAME eq {exe}")]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.output().map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&exe.to_lowercase())).unwrap_or(false)
    })
}

/// Multiplie par `ratio` le nombre qui suit `prefix` dans `text` (entre guillemets si `quoted`).
fn scale_number(text: &mut String, prefix: &str, quoted: bool, ratio: f64, label: &str, changes: &mut Vec<Change>) -> bool {
    let Some(at) = text.find(prefix) else { return false };
    let mut start = at + prefix.len();
    let bytes = text.as_bytes();
    while start < bytes.len() && (bytes[start] == b' ' || bytes[start] == b'\t') {
        start += 1;
    }
    if quoted {
        if bytes.get(start) != Some(&b'"') {
            return false;
        }
        start += 1;
    }
    let mut end = start;
    while end < bytes.len() && (bytes[end].is_ascii_digit() || matches!(bytes[end], b'.' | b'-' | b'+' | b'e' | b'E')) {
        end += 1;
    }
    let Ok(old) = text[start..end].parse::<f64>() else { return false };
    let new = fmt_precise(old * ratio);
    changes.push(Change { label: label.to_string(), old: text[start..end].to_string(), new: new.clone() });
    text.replace_range(start..end, &new);
    true
}

fn fmt_precise(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0');
    if s.ends_with('.') {
        format!("{s}0")
    } else {
        s.to_string()
    }
}

/// Prépare la modification : renvoie le fichier, son nouveau contenu et la liste des changements.
/// Toutes les sensibilités liées (verticale, visée dans la mire) sont multipliées par le même
/// facteur, pour conserver les rapports actuels du joueur. Rien n'est écrit ici.
pub fn plan(g: &GameReport, new_hip: f64) -> Result<(PathBuf, String, Vec<Change>), String> {
    let old = g.hip_value.filter(|v| *v > 0.0).ok_or(tr("Réglage actuel inconnu pour ce jeu."))?;
    if !(new_hip.is_finite() && new_hip > 0.0) {
        return Err(tr("Valeur calculée invalide.").into());
    }
    let ratio = new_hip / old;
    let path = PathBuf::from(g.files.first().ok_or(tr("Fichier de réglages introuvable."))?);
    let mut text = read(&path).ok_or(tr("Lecture du fichier de réglages impossible."))?;
    let mut ch = Vec::new();
    let ok = match g.name.as_str() {
        "ROB RUN" => {
            let ok = scale_number(&mut text, "\"sensinivity_volume\":", false, ratio, tr("Sensibilité"), &mut ch);
            scale_number(&mut text, "\"sensinivity_volume_aim\":", false, ratio, tr("Sensibilité en visée"), &mut ch);
            ok
        }
        "Arma 3" => {
            let ok = scale_number(&mut text, "mouseSensitivityX=", false, ratio, tr("Sensibilité horizontale"), &mut ch);
            scale_number(&mut text, "mouseSensitivityY=", false, ratio, tr("Sensibilité verticale"), &mut ch);
            ok
        }
        "Counter-Strike 2" => scale_number(&mut text, "\"sensitivity\"", true, ratio, tr("Sensibilité"), &mut ch),
        _ => return Err(tr("L'écriture n'est pas prise en charge pour ce jeu.").into()),
    };
    if !ok {
        return Err(tr("Le réglage de sensibilité est introuvable dans le fichier : rien n'a été modifié.").into());
    }
    Ok((path, text, ch))
}

/// Parcourt les disques de ce PC. Rapide : quelques dizaines de petits fichiers lus.
pub fn scan() -> Scan {
    let libs = steam_libraries();
    let installed = steam_games(&libs);
    let docs = doc_dirs();

    // (appid Steam, rapport éventuel)
    let found: Vec<(u64, &str, Option<GameReport>)> = vec![
        (107410, "Arma 3", arma3(&docs)),
        (221100, "DayZ", dayz(&docs)),
        (236390, "War Thunder", war_thunder(&docs)),
        (2807960, "Battlefield 6", battlefield6(&docs)),
        (1874880, "Arma Reforger", reforger(&docs)),
        (730, "Counter-Strike 2", cs2(&libs)),
        (1172470, "Apex Legends", apex()),
        (0, "Valorant", valorant()),
        (202970, "Call of Duty: Black Ops II", black_ops2(&libs)),
        (4262460, "ROB RUN", rob_run()),
    ];

    let mut games = Vec::new();
    let mut known_ids = Vec::new();
    for (appid, name, report) in found {
        known_ids.push(appid);
        let is_installed = installed.iter().any(|g| g.appid == appid || g.name.eq_ignore_ascii_case(name));
        match report {
            Some(mut r) => {
                r.installed = is_installed || appid == 0;
                r.modified = r
                    .files
                    .iter()
                    .map(|f| mtime(Path::new(f)).duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0))
                    .max()
                    .unwrap_or(0);
                games.push(r);
            }
            None if is_installed => games.push(GameReport {
                name: name.to_string(),
                installed: true,
                files: Vec::new(),
                sections: Vec::new(),
                notes: vec![
                    tr("Jeu installé, mais aucun fichier de réglages trouvé : lancez-le une fois, puis rescannez.").into()
                ],
                deg_per_count: None,
                hip_value: None,
                ads_value: None,
                modified: 0,
                hfov: None,
                verified: true,
            }),
            None => {}
        }
    }
    games.sort_by_key(|g| !g.installed);

    let mut others: Vec<String> = installed
        .iter()
        .filter(|g| !known_ids.contains(&g.appid) && !games.iter().any(|k: &GameReport| k.name.eq_ignore_ascii_case(&g.name)))
        .map(|g| g.name.clone())
        .collect();
    others.sort();
    Scan { libraries: libs.iter().map(|l| show(l)).collect(), games, others }
}

/// Rapport texte, pour comparer plusieurs PC ou demander l'ajout d'un jeu.
pub fn report_text(scan: &Scan) -> String {
    let mut s = String::new();
    let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
    s.push_str(&format!("Sens Finder - réglages de visée importés ({pc})\n\nBibliothèques Steam :\n"));
    for l in &scan.libraries {
        s.push_str(&format!("  {l}\n"));
    }
    for g in &scan.games {
        s.push_str(&format!(
            "\n== {} ({}) ==\n",
            g.name,
            if g.installed { tr("installé") } else { tr("réglages trouvés, jeu non installé sur ce PC") }
        ));
        for sec in &g.sections {
            s.push_str(&format!("  {}\n", sec.title));
            for (k, v) in &sec.items {
                s.push_str(&format!("    {k} : {v}\n"));
            }
        }
        for n in &g.notes {
            s.push_str(&trf("  Note : {0}\n", std::slice::from_ref(n)));
        }
        for f in &g.files {
            s.push_str(&trf("  Fichier : {0}\n", std::slice::from_ref(f)));
        }
    }
    s.push_str(tr("\nAutres jeux Steam installés (sans import) :\n"));
    for o in &scan.others {
        s.push_str(&format!("  {o}\n"));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_readers() {
        let arma = "fovTop=0.75;\nsensitivity=\"Medium\";\nmouseSensitivityX=0.68495297;\n";
        assert_eq!(eq_val(arma, "mouseSensitivityX").as_deref(), Some("0.68495297"));
        assert_eq!(eq_val(arma, "fov"), None);
        let bf = "GstInput.MouseSensitivity 0.015000\nGstInput.MouseSensitivityVehicle 0.420000\n";
        assert_eq!(sp_val(bf, "GstInput.MouseSensitivity").as_deref(), Some("0.015000"));
        let wt = "    mouseSens:r=0.5\n    mouseSmooth:b=no\n";
        assert_eq!(blk_val(wt, "mouseSens").as_deref(), Some("0.5"));
        assert_eq!(on_off(&blk_val(wt, "mouseSmooth").unwrap()), "désactivé");
        let vcfg = "\t\"sensitivity\"\t\t\"1.25\"\n";
        assert_eq!(q_val(vcfg, "sensitivity").as_deref(), Some("1.25"));
        let cod = "seta sensitivity \"5\"\nmouse_sensitivity \"2.0\"\n";
        assert_eq!(cvar_val(cod, "sensitivity").as_deref(), Some("5"));
        assert_eq!(cvar_val(cod, "mouse_sensitivity").as_deref(), Some("2.0"));
        assert!((hfov_from_vertical(89.0, 16.0 / 9.0) - 120.4).abs() < 0.1);
    }

    #[test]
    fn scales_settings_in_place() {
        let mut ch = Vec::new();
        let mut rob =
            String::from(r#"{"a":1,"sensinivity_volume":0.289999992,"sensinivity_volume_aim":0.180000007,"hold_aim":true}"#);
        assert!(scale_number(&mut rob, "\"sensinivity_volume\":", false, 0.5, "s", &mut ch));
        assert!(scale_number(&mut rob, "\"sensinivity_volume_aim\":", false, 0.5, "a", &mut ch));
        assert_eq!(rob, r#"{"a":1,"sensinivity_volume":0.145,"sensinivity_volume_aim":0.09,"hold_aim":true}"#);
        assert!(serde_json::from_str::<serde_json::Value>(&rob).is_ok());
        let mut arma = String::from("revMouse=0;\nmouseSensitivityX=0.68495297;\nmouseSensitivityY=0.64576775;\nfovTop=0.75;\n");
        assert!(scale_number(&mut arma, "mouseSensitivityX=", false, 2.0, "x", &mut ch));
        assert!(arma.contains("mouseSensitivityX=1.369906;\nmouseSensitivityY=0.64576775;"));
        let mut cs = String::from("\t\"zoom_sensitivity_ratio\"\t\"0.8\"\n\t\"sensitivity\"\t\t\"1.227\"\n");
        assert!(scale_number(&mut cs, "\"sensitivity\"", true, 2.0, "s", &mut ch));
        assert_eq!(cs, "\t\"zoom_sensitivity_ratio\"\t\"0.8\"\n\t\"sensitivity\"\t\t\"2.454\"\n");
        assert!(!scale_number(&mut cs, "\"absent\"", true, 2.0, "s", &mut ch));
    }

    /// `plan` sur une copie d'un fichier ROB RUN : les deux sensibilités suivent le même facteur,
    /// le reste du fichier est intact, et rien n'est écrit sur le disque.
    #[test]
    fn plans_rob_run_change_without_writing() {
        let original = r#"{"sound_volume":0.31,"sensinivity_volume":0.29,"sensinivity_volume_aim":0.18,"hold_aim":true}"#;
        let path = std::env::temp_dir().join(format!("sens-finder-test-{}.dat", std::process::id()));
        fs::write(&path, original).unwrap();
        let g = GameReport {
            name: "ROB RUN".into(),
            installed: true,
            files: vec![show(&path)],
            sections: Vec::new(),
            notes: Vec::new(),
            deg_per_count: None,
            hip_value: Some(0.29),
            ads_value: Some(0.18),
            modified: 0,
            hfov: None,
            verified: true,
        };
        assert!(can_apply(&g));
        let (p, text, changes) = plan(&g, 0.145).unwrap();
        assert_eq!(p, path);
        assert_eq!(text, r#"{"sound_volume":0.31,"sensinivity_volume":0.145,"sensinivity_volume_aim":0.09,"hold_aim":true}"#);
        assert_eq!(changes.len(), 2);
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        assert!(plan(&g, f64::NAN).is_err());
        fs::remove_file(&path).unwrap();
    }

    /// Affiche ce que le scan trouve sur cette machine (cargo test -- --nocapture scan_this_pc).
    #[test]
    fn scan_this_pc() {
        println!("{}", report_text(&scan()));
    }
}
