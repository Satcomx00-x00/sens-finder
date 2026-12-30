//! État et logique de l'application, indépendants de l'affichage : réglages, mesures,
//! recommandation, jeu cible, journal, et pilotage des processus auxiliaires
//! (test de visée, compteur de tour complet, mesure du DPI).

use crate::crosshair::Crosshair;
use crate::games;
use crate::i18n;
use crate::i18n::{tr, trf};
use crate::optimizer::{
    bias_fit, composite, recommend, suggest, time_model, BiasFit, Block, Range, Rec, Rng, TimeModel, Weights,
};
use crate::play::PlayConfig;
use crate::system;
use crate::update::{Status as UpdateStatus, Updater};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{SystemTime, UNIX_EPOCH};

/// (nom, degrés de rotation par count à sensibilité 1).
pub const GAMES: [(&str, f64); 4] = [
    ("CS2 / Apex Legends (Source)", 0.022),
    ("Valorant", 0.07),
    ("Overwatch 2", 0.0066),
    ("Fortnite (sensibilité X en %)", 0.005555),
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub dpi: f64,
    pub fov: f64,
    pub min_cm: f64,
    pub max_cm: f64,
    pub n_blocks: u32,
    pub flick_dur: f64,
    pub track_dur: f64,
    /// 1.0 = uniquement flicks, 0.0 = uniquement suivi.
    pub w_flick: f64,
    pub game: usize,
    /// Sensibilité actuelle saisie à la main dans un jeu de la liste `GAMES` (0 = non renseignée).
    pub cur_sens: f64,
    pub calib_cm: f64,
    /// Sensibilité actuelle reprise d'un jeu, en cm pour 360° (0 = aucune).
    pub cur_cm_direct: f64,
    pub cur_label: String,
    /// Distance (cm) mesurée par le joueur pour 360° dans un jeu, avec son réglage actuel.
    pub measured: BTreeMap<String, f64>,
    /// Jeu pour lequel on cherche la sensibilité (nom tel que détecté).
    pub target_game: String,
    /// La détection automatique a déjà rempli les réglages une première fois.
    pub auto_done: bool,
    /// Code de langue choisi ; vide = celle de Windows.
    pub language: String,
    pub theme: u8,
    pub crosshair: Crosshair,
    pub sidebar_collapsed: bool,
    /// Mises à jour : voir `update::AUTOMATIC`, `NOTIFY` et `OFF`.
    pub updates: u8,
    /// Position et taille de la fenêtre à la dernière fermeture : x, y, largeur, hauteur.
    pub window: Option<[f32; 4]>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dpi: 800.0,
            fov: 103.0,
            min_cm: 15.0,
            max_cm: 70.0,
            n_blocks: 10,
            flick_dur: 15.0,
            track_dur: 10.0,
            w_flick: 0.6,
            game: 0,
            cur_sens: 0.0,
            calib_cm: 10.0,
            cur_cm_direct: 0.0,
            cur_label: String::new(),
            measured: BTreeMap::new(),
            target_game: String::new(),
            auto_done: false,
            language: String::new(),
            theme: 0,
            crosshair: Crosshair::default(),
            sidebar_collapsed: false,
            updates: crate::update::AUTOMATIC,
            window: None,
        }
    }
}

impl Settings {
    pub fn weights(&self) -> Weights {
        Weights { flick: self.w_flick, track: 1.0 - self.w_flick }
    }
    pub fn range(&self) -> Range {
        Range { min: self.min_cm, max: self.max_cm }
    }
    pub fn current_cm(&self) -> Option<f64> {
        if self.cur_cm_direct > 0.0 {
            return Some(self.cur_cm_direct);
        }
        (self.cur_sens > 0.0).then(|| 360.0 * 2.54 / (self.cur_sens * self.dpi * GAMES[self.game.min(GAMES.len() - 1)].1))
    }
    /// Durée estimée d'une session complète, en minutes.
    pub fn session_minutes(&self) -> f64 {
        let per_block = 1.5
            + 3.0
            + if self.w_flick > 0.01 { self.flick_dur } else { 0.0 }
            + if self.w_flick < 0.99 { self.track_dur + 2.2 } else { 0.0 }
            + 2.0;
        (per_block * self.n_blocks as f64 / 60.0).ceil()
    }
}

/// Durées prédéfinies d'une session : (nom, blocs, flicks en s, suivi en s).
pub const PRESETS: [(&str, u32, f64, f64); 3] =
    [("Rapide", 6, 10.0, 6.0), ("Standard", 10, 15.0, 10.0), ("Approfondie", 16, 20.0, 12.0)];

/// Résumé d'une session jouée, pour suivre la progression.
pub struct SessionStats {
    pub throughput: Option<f64>,
    pub tracking: Option<f64>,
}

/// Une ligne du journal : session terminée, réglage appliqué dans un jeu, ou restauration.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub date: String,
    pub kind: String,
    pub game: String,
    pub summary: String,
    pub details: Vec<String>,
    /// Fichier de jeu modifié, et copie de son état d'avant (vides pour une session).
    pub file: String,
    pub backup: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub settings: Settings,
    pub blocks: Vec<Block>,
    pub history: Vec<HistoryEntry>,
}

/// Lit un fichier de données ; `None` s'il est absent ou illisible.
fn load_store(path: &Path) -> Option<Store> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut store: Store = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    store.settings.crosshair = store.settings.crosshair.clamped();
    Some(store)
}

/// Charge les données. Un fichier illisible est mis de côté (jamais écrasé) et la copie
/// précédente est reprise.
fn load_or_recover(path: &Path) -> Store {
    if let Some(s) = load_store(path) {
        return s;
    }
    if path.is_file() {
        let _ = std::fs::rename(path, path.with_extension(format!("corrupt-{}.json", now_secs())));
    }
    load_store(&path.with_extension("json.bak")).unwrap_or_default()
}

/// Écrit d'abord à côté puis remplace, en gardant la version précédente en `.bak`.
fn write_store(path: &Path, store: &Store) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(store).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    if load_store(path).is_some() {
        std::fs::copy(path, path.with_extension("json.bak"))?;
    }
    std::fs::rename(&tmp, path)
}

fn documents() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Documents")
}

pub fn data_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("sens-finder").join("data.json")
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Date et heure locales, lisibles.
fn now_string() -> String {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeParts {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    extern "system" {
        fn GetLocalTime(st: *mut SystemTimeParts);
    }
    let mut st = SystemTimeParts::default();
    // SAFETY: GetLocalTime remplit la structure fournie et n'a pas d'autre effet.
    unsafe { GetLocalTime(&mut st) };
    format!("{:02}/{:02}/{} {:02}:{:02}", st.day, st.month, st.year, st.hour, st.minute)
}

/// Lance ce même exécutable dans un mode auxiliaire et renvoie ses lignes de sortie.
fn spawn_helper(args: &[&str], with_stdin: bool) -> std::io::Result<(Child, Receiver<String>)> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(args).stdout(Stdio::piped());
    if with_stdin {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn()?;
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            use std::io::BufRead;
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    Ok((child, rx))
}

/// Mesure en cours d'un tour complet dans un jeu (processus `--count360`).
pub struct Measure {
    pub game: String,
    child: Child,
    rx: Receiver<String>,
    pub counting: bool,
}

/// Session de test en cours (processus `--play`).
pub struct Session {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    /// Numéro du prochain bloc attendu.
    order: u32,
}

pub struct Core {
    pub store: Store,
    pub path: PathBuf,
    rng: Rng,
    pub rec: Option<Rec>,
    pub bias: Option<BiasFit>,
    pub time_model: Option<TimeModel>,
    pub scores: Vec<Option<f64>>,
    pub scan: games::Scan,
    pub mouse: system::MouseInfo,
    session_id: u64,
    pub session: Option<Session>,
    pub measure: Option<Measure>,
    calib: Option<(Child, Receiver<String>)>,
    pub calib_result: Option<f64>,
    pub apply_msg: Option<String>,
    pub report_msg: Option<String>,
    pub save_error: Option<String>,
    pub updater: Updater,
}

impl Drop for Core {
    fn drop(&mut self) {
        self.stop_measure();
        if let Some(mut s) = self.session.take() {
            let _ = s.child.kill();
        }
        if let Some((mut c, _)) = self.calib.take() {
            let _ = c.kill();
        }
    }
}

impl Core {
    pub fn new() -> Self {
        let path = data_path();
        let store = load_or_recover(&path);
        if store.settings.language.is_empty() {
            i18n::set(i18n::system_language());
        } else {
            i18n::set(&store.settings.language);
        }
        let updater = Updater::new(&path);
        let mut core = Core {
            store,
            path,
            rng: Rng::new(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1)),
            rec: None,
            bias: None,
            time_model: None,
            scores: Vec::new(),
            scan: games::scan(),
            mouse: system::detect(),
            session_id: 0,
            session: None,
            measure: None,
            calib: None,
            calib_result: None,
            apply_msg: None,
            report_msg: None,
            save_error: None,
            updater,
        };
        if !core.store.settings.auto_done {
            core.auto_fill();
        }
        core.refresh();
        core
    }

    pub fn save(&mut self) {
        let res = write_store(&self.path, &self.store);
        self.save_error = res.err().map(|e| trf("Sauvegarde impossible : {0}", &[(e).to_string()]));
    }

    /// Recalcule la recommandation et les analyses à partir des mesures.
    pub fn refresh(&mut self) {
        // tirages à graine fixe : mêmes mesures, mêmes chiffres affichés d'un lancement à l'autre
        let s = &self.store.settings;
        self.rec = recommend(&self.store.blocks, s.weights(), s.range(), &mut Rng::new(self.store.blocks.len() as u64 + 1));
        self.bias = bias_fit(&self.store.blocks);
        self.time_model = time_model(&self.store.blocks);
        self.scores = composite(&self.store.blocks, s.weights());
    }

    /// Change la langue et relit ce qui contient du texte.
    pub fn set_language(&mut self, code: &str) {
        self.store.settings.language = code.to_string();
        i18n::set(code);
        self.scan = games::scan();
        self.mouse = system::detect();
        self.apply_msg = None;
        self.report_msg = None;
        self.save();
    }

    pub fn export_file() -> PathBuf {
        documents().join("sens-finder-export.json")
    }

    pub fn export_data(&mut self) {
        let path = Self::export_file();
        self.report_msg = Some(match write_store(&path, &self.store) {
            Ok(()) => trf("Données exportées : {0}", &[path.display().to_string()]),
            Err(e) => trf("Export impossible : {0}", &[e.to_string()]),
        });
    }

    /// Reprend les réglages, mesures et journal du fichier exporté ; l'état actuel reste en `.bak`.
    pub fn import_data(&mut self) {
        let path = Self::export_file();
        match load_store(&path) {
            Some(store) => {
                self.save();
                self.store = store;
                let lang = self.store.settings.language.clone();
                self.set_language(&lang);
                if lang.is_empty() {
                    i18n::set(i18n::system_language());
                }
                self.changed();
                self.report_msg = Some(tr("Données importées.").to_string());
            }
            None => self.report_msg = Some(trf("Aucun fichier exporté lisible : {0}", &[path.display().to_string()])),
        }
    }

    /// Repart de zéro ; la version précédente reste en `.bak`.
    pub fn reset_all(&mut self) {
        let language = self.store.settings.language.clone();
        self.store = Store::default();
        self.store.settings.language = language;
        self.auto_fill();
    }

    /// Sessions jouées, de la plus ancienne à la plus récente.
    pub fn sessions(&self) -> Vec<SessionStats> {
        let mut ids: Vec<u64> = self.store.blocks.iter().map(|b| b.session).collect();
        ids.sort_unstable();
        ids.dedup();
        let mean = |v: Vec<f64>| (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64);
        ids.into_iter()
            .map(|id| {
                let blocks: Vec<&Block> = self.store.blocks.iter().filter(|b| b.session == id).collect();
                SessionStats {
                    throughput: mean(blocks.iter().filter_map(|b| b.tp).collect()),
                    tracking: mean(blocks.iter().filter_map(|b| b.track).collect()),
                }
            })
            .collect()
    }

    /// À appeler après toute modification des réglages ou des mesures par l'interface.
    pub fn changed(&mut self) {
        self.refresh();
        self.save();
    }

    /// Remplit tout ce qui peut l'être sans intervention : DPI, jeu cible, champ de vision,
    /// sensibilité actuelle.
    pub fn auto_fill(&mut self) {
        self.mouse = system::detect();
        self.scan = games::scan();
        if let Some(d) = self.mouse.dpi {
            self.store.settings.dpi = d;
        }
        // le jeu joué le plus récemment parmi ceux installés
        if let Some(g) = self.scan.games.iter().filter(|g| g.installed && !g.sections.is_empty()).max_by_key(|g| g.modified) {
            self.store.settings.target_game = g.name.clone();
        }
        self.apply_target();
        self.store.settings.auto_done = true;
        self.changed();
    }

    pub fn rescan(&mut self) {
        self.scan = games::scan();
        self.report_msg = None;
    }

    pub fn target(&self) -> Option<&games::GameReport> {
        self.scan.games.iter().find(|g| g.name == self.store.settings.target_game)
    }

    pub fn set_target(&mut self, name: &str) {
        self.store.settings.target_game = name.to_string();
        self.apply_target();
        self.changed();
    }

    /// Reprend le champ de vision et la sensibilité actuelle du jeu cible, quand ils sont connus.
    pub fn apply_target(&mut self) {
        let s = &mut self.store.settings;
        let Some(g) = self.scan.games.iter().find(|g| g.name == s.target_game) else { return };
        if let Some(h) = g.hfov {
            s.fov = h.clamp(60.0, 130.0).round();
        }
        let cm = match g.deg_per_count {
            Some(d) if d > 0.0 => Some(360.0 / d / s.dpi * 2.54),
            _ => s.measured.get(&g.name).copied().filter(|m| *m > 0.0),
        };
        match cm {
            Some(cm) => {
                s.cur_cm_direct = cm;
                s.cur_label = g.name.clone();
            }
            None => {
                s.cur_cm_direct = 0.0;
                s.cur_label.clear();
            }
        }
    }

    /// Distance pour 360° d'un jeu avec son réglage actuel, si elle est connue.
    pub fn game_cm(&self, g: &games::GameReport) -> Option<f64> {
        let s = &self.store.settings;
        match g.deg_per_count {
            Some(d) if d > 0.0 => Some(360.0 / d / s.dpi * 2.54),
            _ => s.measured.get(&g.name).copied().filter(|m| *m > 0.0),
        }
    }

    /// Valeur à régler dans le jeu cible pour obtenir `cm` par tour complet.
    pub fn target_value(&self, cm: f64) -> Option<f64> {
        let g = self.target()?;
        Some(g.hip_value? * self.game_cm(g)? / cm)
    }

    /// Sensibilité du prochain bloc. Le 2e bloc d'une session teste la sensibilité
    /// actuelle du joueur si elle n'a encore jamais été mesurée.
    fn choose_cm(&mut self, order: u32) -> f64 {
        let s = &self.store.settings;
        if order == 1 {
            if let Some(cur) = s.current_cm() {
                let in_range = cur >= s.min_cm && cur <= s.max_cm;
                let tested = self.store.blocks.iter().any(|b| (b.cm / cur).ln().abs() < 0.04);
                if in_range && !tested {
                    return cur;
                }
            }
        }
        suggest(&self.store.blocks, s.weights(), s.range(), &mut self.rng)
    }

    /// Si l'optimum estimé touche un bord de la plage de recherche, repousse ce bord
    /// pour que les blocs suivants aillent voir au-delà.
    fn widen_range(&mut self) -> bool {
        let Some(cm) = self.rec.as_ref().map(|r| r.cm) else { return false };
        let s = &mut self.store.settings;
        if cm < s.min_cm * 1.15 && s.min_cm > 6.0 {
            s.min_cm = (s.min_cm * 0.7).max(6.0).round();
            true
        } else if cm > s.max_cm / 1.15 && s.max_cm < 120.0 {
            s.max_cm = (s.max_cm * 1.4).min(120.0).round();
            true
        } else {
            false
        }
    }

    /// La session peut s'arrêter : assez de blocs, optimum bien encadré et loin des bords.
    fn converged(&self) -> bool {
        let s = &self.store.settings;
        let in_session = self.store.blocks.iter().filter(|b| b.session == self.session_id).count();
        match &self.rec {
            Some(r) => in_session >= 6 && r.n >= 8 && r.hi / r.lo < 1.35 && r.cm > s.min_cm * 1.15 && r.cm < s.max_cm / 1.15,
            None => false,
        }
    }

    // ---------- session de test ----------

    pub fn start_session(&mut self) {
        if self.session.is_some() {
            return;
        }
        self.session_id = now_secs();
        let first_cm = self.choose_cm(0);
        let s = &self.store.settings;
        let cfg = PlayConfig {
            dpi: s.dpi,
            fov_deg: s.fov,
            flick_dur: s.flick_dur,
            track_dur: s.track_dur,
            do_flick: s.w_flick > 0.01,
            do_track: s.w_flick < 0.99,
            n_blocks: s.n_blocks,
            session: self.session_id,
            first_cm,
            lang: i18n::current().to_string(),
            crosshair: s.crosshair,
        };
        let started = spawn_helper(&["--play"], true).and_then(|(mut child, rx)| {
            let mut stdin = child.stdin.take().ok_or_else(|| std::io::Error::other(tr("pas d'entrée standard")))?;
            let line = serde_json::to_string(&cfg).map_err(std::io::Error::other)?;
            writeln!(stdin, "{line}")?;
            stdin.flush()?;
            Ok(Session { child, stdin, rx, order: 0 })
        });
        match started {
            Ok(s) => {
                self.apply_msg = None;
                self.session = Some(s);
            }
            Err(e) => self.apply_msg = Some(trf("Impossible de lancer le test : {0}", &[(e).to_string()])),
        }
    }

    fn poll_session(&mut self) -> bool {
        let mut lines = Vec::new();
        let mut ended = false;
        match &mut self.session {
            Some(s) => loop {
                match s.rx.try_recv() {
                    Ok(l) => lines.push(l),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended = true;
                        break;
                    }
                }
            },
            None => return false,
        }
        let changed = !lines.is_empty() || ended;
        for line in lines {
            if let Some(json) = line.strip_prefix("BLOCK ") {
                let Ok(block) = serde_json::from_str::<Block>(json) else { continue };
                self.store.blocks.push(block);
                self.refresh();
                if self.widen_range() {
                    self.refresh();
                }
                self.save();
                let order = self.session.as_ref().map_or(0, |s| s.order) + 1;
                let reply = if self.converged() { "END".to_string() } else { format!("NEXT {}", self.choose_cm(order)) };
                if let Some(s) = &mut self.session {
                    s.order = order;
                    let _ = writeln!(s.stdin, "{reply}");
                    let _ = s.stdin.flush();
                }
            } else if line == "QUIT" {
                ended = true;
            }
        }
        if ended {
            if let Some(mut s) = self.session.take() {
                let _ = s.child.wait();
            }
            self.refresh();
            self.log_session();
        }
        changed
    }

    /// Note dans le journal la recommandation obtenue à la fin d'une session.
    fn log_session(&mut self) {
        let n = self.store.blocks.iter().filter(|b| b.session == self.session_id).count();
        if n == 0 {
            return;
        }
        let mut details = Vec::new();
        let summary = match &self.rec {
            Some(r) => {
                if let Some(v) = self.target_value(r.cm) {
                    details.push(trf("Soit {0} dans {1}", &[format!("{:.3}", v), (self.store.settings.target_game).to_string()]));
                }
                if let Some(m) = &self.time_model {
                    details.push(trf("D'après les trajectoires seules : {0} cm", &[format!("{:.1}", m.cm_star)]));
                }
                trf(
                    "{0} blocs joués. Recommandation : {1} cm par tour complet (entre {2} et {3})",
                    &[(n).to_string(), format!("{:.1}", r.cm), format!("{:.0}", r.lo), format!("{:.0}", r.hi)],
                )
            }
            None => trf("{0} blocs joués. Pas encore assez de mesures pour une recommandation.", &[(n).to_string()]),
        };
        self.store.history.push(HistoryEntry {
            date: now_string(),
            kind: "Session".into(),
            game: self.store.settings.target_game.clone(),
            summary,
            details,
            ..Default::default()
        });
        self.save();
    }

    // ---------- mesure d'un tour complet (F7) ----------

    pub fn start_measure(&mut self) {
        self.stop_measure();
        let game = self.store.settings.target_game.clone();
        match spawn_helper(&["--count360"], false) {
            Ok((child, rx)) => {
                self.apply_msg = None;
                self.measure = Some(Measure { game, child, rx, counting: false });
            }
            Err(e) => self.apply_msg = Some(trf("Impossible de lancer la mesure : {0}", &[(e).to_string()])),
        }
    }

    pub fn stop_measure(&mut self) {
        if let Some(mut m) = self.measure.take() {
            let _ = m.child.kill();
            let _ = m.child.wait();
        }
    }

    fn poll_measure(&mut self) -> bool {
        let Some(m) = &mut self.measure else { return false };
        let mut changed = false;
        let mut finished: Option<Result<f64, String>> = None;
        loop {
            match m.rx.try_recv() {
                Ok(line) => {
                    changed = true;
                    if line == "START" {
                        m.counting = true;
                    } else if let Some(n) = line.strip_prefix("RESULT ").and_then(|v| v.trim().parse::<f64>().ok()) {
                        finished = Some(if n >= 300.0 {
                            Ok(n)
                        } else {
                            Err(tr("Mesure trop courte : la souris n'a presque pas bougé entre les deux F7. Recommencez.").into())
                        });
                    } else if line == "TIMEOUT" {
                        finished = Some(Err(tr("Mesure abandonnée : aucun tour complet en 3 minutes.").into()));
                    } else if line.starts_with("ERROR") {
                        finished = Some(Err(tr("Le compteur n'a pas pu lire la souris.").into()));
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    changed = true;
                    finished.get_or_insert(Err(tr("La mesure s'est arrêtée sans résultat.").into()));
                    break;
                }
            }
        }
        if let Some(res) = finished {
            let game = m.game.clone();
            self.stop_measure();
            match res {
                Ok(counts) => {
                    let cm = counts / self.store.settings.dpi * 2.54;
                    self.store.settings.measured.insert(game.clone(), cm);
                    self.apply_target();
                    self.apply_msg = Some(trf(
                        "Tour complet dans {0} : {1} counts, soit {2} cm.",
                        &[(game).to_string(), format!("{:.0}", counts), format!("{:.1}", cm)],
                    ));
                    self.changed();
                }
                Err(e) => self.apply_msg = Some(e),
            }
        }
        changed
    }

    // ---------- vérification du DPI à la règle ----------

    pub fn start_calib(&mut self) {
        if self.calib.is_some() {
            return;
        }
        let cm = format!("{}", self.store.settings.calib_cm);
        match spawn_helper(&["--calib", &cm, i18n::current()], false) {
            Ok(c) => self.calib = Some(c),
            Err(e) => self.apply_msg = Some(trf("Impossible de lancer la mesure du DPI : {0}", &[(e).to_string()])),
        }
    }

    fn poll_calib(&mut self) -> bool {
        let Some((_, rx)) = &self.calib else { return false };
        let mut done = false;
        loop {
            match rx.try_recv() {
                Ok(line) => {
                    if let Some(v) = line.strip_prefix("DPI ").and_then(|v| v.trim().parse::<f64>().ok()) {
                        self.calib_result = Some(v);
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }
        if done {
            if let Some((mut c, _)) = self.calib.take() {
                let _ = c.wait();
            }
        }
        done
    }

    /// Lit ce que les processus auxiliaires ont envoyé. Renvoie vrai si l'affichage doit être refait.
    pub fn poll(&mut self) -> bool {
        let a = self.poll_session();
        let b = self.poll_measure();
        let c = self.poll_calib();
        let d = self.poll_update();
        a || b || c || d
    }

    /// Cherche une mise à jour ; `asked` si l'utilisateur l'a demandé (le résultat est alors annoncé).
    pub fn check_updates(&mut self, asked: bool) {
        self.updater.check(self.store.settings.updates, asked);
    }

    pub fn set_update_mode(&mut self, mode: u8) {
        self.store.settings.updates = mode;
        crate::update::set_mode(mode);
        self.save();
    }

    fn poll_update(&mut self) -> bool {
        if !self.updater.poll() {
            return false;
        }
        let asked = self.updater.asked;
        match &self.updater.status {
            UpdateStatus::Ready(s) => {
                self.apply_msg = Some(trf("Version {0} prête à être installée.", std::slice::from_ref(&s.version)))
            }
            UpdateStatus::Available(r) => self.apply_msg = Some(trf("Version {0} disponible.", std::slice::from_ref(&r.version))),
            UpdateStatus::UpToDate if asked => self.apply_msg = Some(tr("Vous avez la dernière version.").to_string()),
            UpdateStatus::Failed(e) if asked => self.apply_msg = Some(e.clone()),
            _ => {}
        }
        true
    }

    // ---------- écriture dans les jeux ----------

    /// Copie un fichier de jeu dans le dossier de sauvegardes avant de le modifier.
    fn backup(&self, file: &Path, game: &str) -> Result<PathBuf, String> {
        let dir = self.path.parent().map(|p| p.join("backups")).ok_or(tr("Dossier de sauvegarde introuvable."))?;
        std::fs::create_dir_all(&dir).map_err(|e| trf("Sauvegarde impossible : {0}", &[(e).to_string()]))?;
        let safe: String = game.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let dest = dir.join(format!("{stamp}_{safe}_{name}"));
        std::fs::copy(file, &dest).map_err(|e| trf("Sauvegarde impossible : {0}", &[(e).to_string()]))?;
        Ok(dest)
    }

    /// Après modification d'un fichier de jeu : relit les réglages et garde cohérente la
    /// distance pour 360° mesurée par le joueur (elle varie en sens inverse du réglage).
    fn after_file_change(&mut self, game: &str, old_hip: Option<f64>) {
        self.scan = games::scan();
        let new_hip = self.scan.games.iter().find(|g| g.name == game).and_then(|g| g.hip_value);
        if let (Some(o), Some(n)) = (old_hip, new_hip) {
            if let Some(m) = self.store.settings.measured.get_mut(game) {
                if *m > 0.0 && n > 0.0 {
                    *m *= o / n;
                }
            }
        }
        self.apply_target();
        self.changed();
    }

    /// Écrit la sensibilité recommandée dans le fichier de réglages du jeu cible.
    pub fn do_apply(&mut self) {
        let Some(cm) = self.rec.as_ref().map(|r| r.cm) else { return };
        let Some(value) = self.target_value(cm) else { return };
        let name = self.store.settings.target_game.clone();
        let Some(g) = self.scan.games.iter().find(|g| g.name == name) else { return };
        let old_hip = g.hip_value;
        let res = (|| -> Result<HistoryEntry, String> {
            if games::running(g) {
                return Err(trf("{0} est en cours d'exécution : fermez-le, puis réessayez.", std::slice::from_ref(&(name))));
            }
            let (path, text, changes) = games::plan(g, value)?;
            let backup = self.backup(&path, &name)?;
            std::fs::write(&path, text).map_err(|e| trf("Écriture impossible : {0}", &[(e).to_string()]))?;
            Ok(HistoryEntry {
                date: now_string(),
                kind: "Réglage appliqué".into(),
                game: name.clone(),
                summary: trf("Sensibilité réglée pour {0} cm par tour complet", &[format!("{:.1}", cm)]),
                details: changes.iter().map(|c| format!("{} : {} -> {}", c.label, c.old, c.new)).collect(),
                file: path.display().to_string(),
                backup: backup.display().to_string(),
            })
        })();
        match res {
            Ok(e) => {
                self.apply_msg =
                    Some(trf("Réglage appliqué dans {0}. Annulable depuis l'onglet Historique.", std::slice::from_ref(&(name))));
                self.store.history.push(e);
                self.after_file_change(&name, old_hip);
            }
            Err(e) => self.apply_msg = Some(e),
        }
    }

    /// Remet un fichier de jeu dans l'état d'avant l'entrée `i` du journal.
    pub fn do_restore(&mut self, i: usize) {
        let Some(entry) = self.store.history.get(i).cloned() else { return };
        let old_hip = self.scan.games.iter().find(|g| g.name == entry.game).and_then(|g| g.hip_value);
        let res = (|| -> Result<HistoryEntry, String> {
            if let Some(g) = self.scan.games.iter().find(|g| g.name == entry.game) {
                if games::running(g) {
                    return Err(trf(
                        "{0} est en cours d'exécution : fermez-le, puis réessayez.",
                        std::slice::from_ref(&(entry.game)),
                    ));
                }
            }
            let file = PathBuf::from(&entry.file);
            let current = self.backup(&file, &entry.game)?;
            std::fs::copy(&entry.backup, &file).map_err(|e| trf("Restauration impossible : {0}", &[(e).to_string()]))?;
            Ok(HistoryEntry {
                date: now_string(),
                kind: "Restauration".into(),
                game: entry.game.clone(),
                summary: trf("Retour à l'état d'avant « {0} » du {1}", &[(entry.kind).to_string(), (entry.date).to_string()]),
                details: Vec::new(),
                file: entry.file.clone(),
                backup: current.display().to_string(),
            })
        })();
        match res {
            Ok(e) => {
                self.apply_msg = Some(trf("Réglages de {0} restaurés.", std::slice::from_ref(&(entry.game))));
                self.store.history.push(e);
                self.after_file_change(&entry.game, old_hip);
            }
            Err(e) => self.apply_msg = Some(e),
        }
    }

    pub fn export_report(&mut self) {
        let pc = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "pc".into());
        let dir = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Documents");
        let path = dir.join(format!("sens-finder-{pc}.txt"));
        self.report_msg = Some(match std::fs::write(&path, games::report_text(&self.scan)) {
            Ok(()) => trf("Rapport écrit : {0}", &[(path.display()).to_string()]),
            Err(e) => trf("Export impossible : {0}", &[(e).to_string()]),
        });
    }
}
