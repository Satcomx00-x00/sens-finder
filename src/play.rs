//! Modes auxiliaires plein écran, lancés dans un processus séparé par l'interface :
//!  - `--play` : la session de test de visée ;
//!  - `--calib <cm>` : la vérification du DPI à la règle.
//!
//! Ils ont besoin des mouvements bruts de la souris et d'un rendu à latence minimale,
//! d'où un moteur d'affichage distinct de celui de l'interface.
//!
//! Protocole de `--play` (une ligne par message) :
//!  - entrée : la configuration JSON, puis après chaque bloc `NEXT <cm>` ou `END` ;
//!  - sortie : `BLOCK <json>` à la fin de chaque bloc, `QUIT` à la fermeture.

use crate::crosshair::Crosshair;
use crate::game::{Config, Game, Outcome};
use crate::i18n::{self, tr, trf};
use crate::textimg::Texts;
use eframe::egui::{self, Align2, Pos2};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};
use std::sync::mpsc::Receiver;

#[derive(Serialize, Deserialize)]
pub struct PlayConfig {
    pub dpi: f64,
    pub fov_deg: f64,
    pub flick_dur: f64,
    pub track_dur: f64,
    pub do_flick: bool,
    pub do_track: bool,
    pub n_blocks: u32,
    pub session: u64,
    pub first_cm: f64,
    pub lang: String,
    pub crosshair: Crosshair,
}

fn say(line: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// Variable d'environnement qui lance le test sans prendre l'écran, pour vérifier la liaison
/// avec l'interface.
fn selftest() -> bool {
    std::env::var_os("SENSFINDER_SELFTEST").is_some()
}

fn options(title: &str) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(if selftest() { [480.0, 300.0] } else { [1280.0, 800.0] })
            .with_active(!selftest())
            .with_title(title),
        // pas de synchro verticale : moins de latence entre la souris et l'image
        vsync: false,
        ..Default::default()
    }
}

struct PlayApp {
    cfg: Option<PlayConfig>,
    game: Option<Game>,
    rx: Receiver<String>,
}

impl eframe::App for PlayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.game.is_none() {
            let Some(c) = self.cfg.take() else { return };
            let cfg = Config {
                dpi: c.dpi,
                fov_deg: c.fov_deg,
                flick_dur: c.flick_dur,
                track_dur: c.track_dur,
                do_flick: c.do_flick,
                do_track: c.do_track,
                n_blocks: c.n_blocks,
                session: c.session,
                selftest: selftest(),
                crosshair: c.crosshair,
            };
            self.game = Some(Game::new(ctx, cfg, c.first_cm, c.session ^ 0x5DEE_CE66));
        }
        let Some(g) = &mut self.game else { return };
        while let Ok(line) = self.rx.try_recv() {
            if let Some(cm) = line.strip_prefix("NEXT ").and_then(|v| v.trim().parse::<f64>().ok()) {
                g.next_cm = Some(cm);
            } else if line.trim() == "END" {
                g.end_session();
            }
        }
        match g.frame(ctx) {
            Outcome::Continue => {}
            Outcome::BlockDone(b) => {
                if let Ok(json) = serde_json::to_string(&b) {
                    say(&format!("BLOCK {json}"));
                }
            }
            Outcome::Quit => {
                say("QUIT");
                Game::release(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

pub fn run_play() -> eframe::Result {
    let mut first = String::new();
    let _ = std::io::stdin().lock().read_line(&mut first);
    let Ok(cfg) = serde_json::from_str::<PlayConfig>(first.trim()) else {
        say("QUIT");
        return Ok(());
    };
    i18n::set(&cfg.lang);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let app = PlayApp { cfg: Some(cfg), game: None, rx };
    let res = eframe::run_native("Sens Finder - test", options("Sens Finder - test"), Box::new(|_cc| Ok(Box::new(app))));
    say("QUIT");
    res
}

struct CalibApp {
    cm: f64,
    stage: u8,
    counts: f64,
    grabbed: bool,
    texts: Texts,
}

impl eframe::App for CalibApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.grabbed {
            self.grabbed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(egui::CursorGrab::Confined));
            ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(false));
        }
        let events = ctx.input(|i| i.events.clone());
        let mut done = false;
        for ev in &events {
            match ev {
                egui::Event::MouseMoved(d) if self.stage == 1 => self.counts += d.x as f64,
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. } => {
                    if self.stage == 0 {
                        self.stage = 1;
                        self.counts = 0.0;
                    } else {
                        say(&format!("DPI {:.0}", self.counts.abs() / (self.cm / 2.54)));
                        done = true;
                    }
                }
                egui::Event::Key { key: egui::Key::Escape, pressed: true, .. } => done = true,
                _ => {}
            }
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            let c0 = ui.max_rect().center();
            let color = ui.visuals().text_color();
            let painter = ui.painter().clone();
            let mut line = |dy: f32, s: &str, size: f32| {
                self.texts.draw(&painter, Pos2::new(c0.x, c0.y + dy), Align2::CENTER_CENTER, s, size, color);
            };
            line(-70.0, tr("Mesure du DPI réel"), 32.0);
            if self.stage == 0 {
                line(-20.0, tr("Posez la souris contre une règle, puis cliquez pour démarrer."), 22.0);
            } else {
                line(
                    -20.0,
                    &trf("Déplacez la souris d'exactement {0} cm vers la droite, puis cliquez.", &[format!("{:.0}", self.cm)]),
                    22.0,
                );
                line(24.0, &format!("{:.0} counts", self.counts), 26.0);
            }
            line(76.0, tr("Échap : annuler"), 17.0);
        });
        ctx.set_cursor_icon(egui::CursorIcon::None);
        ctx.request_repaint();
        if done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub fn run_calib(cm: f64, lang: &str) -> eframe::Result {
    i18n::set(lang);
    let app = CalibApp { cm: cm.clamp(1.0, 100.0), stage: 0, counts: 0.0, grabbed: false, texts: Texts::default() };
    eframe::run_native("Sens Finder - DPI", options("Sens Finder - DPI"), Box::new(|_cc| Ok(Box::new(app))))
}
