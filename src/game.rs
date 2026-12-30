//! Le banc d'essai : une salle 3D minimale où l'on mesure flicks et suivi
//! à une sensibilité donnée (cachée au joueur pour éviter l'effet placebo).

use crate::crosshair::Crosshair;
use crate::i18n::{tr, trf};
use crate::optimizer::{Block, Rng};
use crate::textimg::Texts;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke};
use std::f64::consts::PI;

const COUNTDOWN: f64 = 1.5;
const WARMUP: f64 = 3.0;
const TRACK_INTRO: f64 = 1.5;
const TRACK_LEAD: f64 = 0.7;
const TRACK_RADIUS: f64 = 1.6 * PI / 180.0;

const BG: Color32 = Color32::from_rgb(14, 18, 26);
const GRID: Color32 = Color32::from_rgb(44, 58, 80);
const TEXT: Color32 = Color32::from_rgb(225, 230, 240);
const DIM: Color32 = Color32::from_rgb(140, 150, 168);
const TARGET: Color32 = Color32::from_rgb(255, 122, 69);
const ON_TARGET: Color32 = Color32::from_rgb(92, 220, 130);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Countdown,
    Warmup,
    Flick,
    TrackIntro,
    Track,
    Between,
    Finished,
}

pub struct Config {
    pub dpi: f64,
    pub fov_deg: f64,
    pub flick_dur: f64,
    pub track_dur: f64,
    pub do_flick: bool,
    pub do_track: bool,
    pub n_blocks: u32,
    pub session: u64,
    /// Auto-test : ni plein écran, ni capture de la souris, ni pause à la perte du focus.
    pub selftest: bool,
    pub crosshair: Crosshair,
}

pub enum Outcome {
    Continue,
    BlockDone(Block),
    Quit,
}

struct Target {
    yaw: f64,
    pitch: f64,
    dir: [f64; 3],
    /// Rayon angulaire.
    ang: f64,
    /// Distance angulaire depuis le viseur à l'apparition.
    dist: f64,
    t0: f64,
    start_yaw: f64,
    start_pitch: f64,
    /// (temps, avancement le long de l'axe départ→cible, écart latéral), en fraction de la
    /// distance à parcourir : la cible est en (1, 0).
    samples: Vec<(f64, f64, f64)>,
    counted: bool,
}

struct Hit {
    id: f64,
    mt: f64,
    traj: Option<Traj>,
    /// Trajectoire réduite à quelques points, pour l'affichage.
    path: Vec<[f32; 2]>,
}

/// Ce que la trajectoire d'un flick dit de la visée.
struct Traj {
    /// Avancement atteint à la fin du premier mouvement (1 = pile sur la cible).
    endpoint: f64,
    /// Déplacement utile / chemin parcouru.
    eff: f64,
    /// Reprises de mouvement après le premier jet.
    corrections: f64,
    /// Temps entre la fin du premier mouvement et le clic.
    settle: f64,
    /// Temps avant le début du mouvement.
    react: f64,
    /// Durée du premier mouvement, du départ de la main à la fin du jet.
    ballistic: f64,
}

#[derive(Default)]
struct Track {
    y0: f64,
    p0: f64,
    ph: [f64; 3],
    yaw: f64,
    pitch: f64,
    on: f64,
    total: f64,
    on_now: bool,
    /// Erreur angulaire courante et son intégrale sur le temps compté (radians).
    err_now: f64,
    err_sum: f64,
}

pub struct Game {
    cfg: Config,
    idx: u32,
    cm: f64,
    /// Radians par count de souris.
    rad_per_count: f64,
    yaw: f64,
    pitch: f64,
    phase: Phase,
    t0: f64,
    last_now: f64,
    paused: bool,
    target: Option<Target>,
    hits: Vec<Hit>,
    clicks: u32,
    track: Track,
    summary: Vec<String>,
    /// Sensibilité du bloc suivant, fournie par l'application après chaque bloc.
    pub next_cm: Option<f64>,
    rng: Rng,
    segs: Vec<[[f64; 3]; 2]>,
    aspect: f64,
    texts: Texts,
}

fn dir(yaw: f64, pitch: f64) -> [f64; 3] {
    [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn room() -> Vec<[[f64; 3]; 2]> {
    let (h, lo, hi) = (12.0, -2.5, 6.0);
    let mut s = Vec::new();
    for k in -6..=6 {
        let c = k as f64 * 2.0;
        for y in [lo, hi] {
            s.push([[-h, y, c], [h, y, c]]);
            s.push([[c, y, -h], [c, y, h]]);
        }
        for e in [-h, h] {
            s.push([[c, lo, e], [c, hi, e]]);
            s.push([[e, lo, c], [e, hi, c]]);
        }
    }
    for e in [-h, h] {
        s.push([[-h, 1.75, e], [h, 1.75, e]]);
        s.push([[e, 1.75, -h], [e, 1.75, h]]);
    }
    s
}

/// Analyse la trajectoire d'un flick. Le premier mouvement (balistique) se termine quand la
/// vitesse retombe sous 15 % de son pic ; ce qui suit est de la correction.
fn analyze(samples: &[(f64, f64, f64)], t_hit: f64) -> Option<Traj> {
    if samples.len() < 3 {
        return None;
    }
    const STEP: f64 = 0.008;
    let t_start = samples[0].0;
    let t_end = t_hit.max(samples[samples.len() - 1].0);
    let n = ((t_end - t_start) / STEP).ceil() as usize + 1;
    if n < 4 {
        return None;
    }
    // rééchantillonnage régulier (dernière position connue)
    let (mut p, mut q) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut j, mut lp, mut lq) = (0, 0.0, 0.0);
    for i in 0..n {
        let t = t_start + i as f64 * STEP;
        while j < samples.len() && samples[j].0 <= t + 1e-9 {
            lp = samples[j].1;
            lq = samples[j].2;
            j += 1;
        }
        p.push(lp);
        q.push(lq);
    }
    let smooth =
        |v: &[f64]| -> Vec<f64> { (0..n).map(|i| (v[i.saturating_sub(1)] + v[i] + v[(i + 1).min(n - 1)]) / 3.0).collect() };
    let along: Vec<f64> = (0..n).map(|i| if i == 0 { 0.0 } else { (p[i] - p[i - 1]) / STEP }).collect();
    let speed: Vec<f64> = (0..n).map(|i| if i == 0 { 0.0 } else { (p[i] - p[i - 1]).hypot(q[i] - q[i - 1]) / STEP }).collect();
    let (along, speed) = (smooth(&along), smooth(&speed));
    let peak = (0..n).max_by(|&a, &b| along[a].total_cmp(&along[b]))?;
    if along[peak] <= 0.0 {
        return None;
    }
    let end = (peak + 1..n).find(|&i| along[i] < 0.15 * along[peak]).unwrap_or(n - 1);
    // corrections : chaque reprise de mouvement après le premier jet
    let threshold = 0.10 * along[peak];
    let (mut corrections, mut moving) = (0u32, false);
    for &v in &speed[(end + 1).min(n)..] {
        let now_moving = v > threshold;
        if now_moving && !moving {
            corrections += 1;
        }
        moving = now_moving;
    }
    let length: f64 = samples.windows(2).map(|w| (w[1].1 - w[0].1).hypot(w[1].2 - w[0].2)).sum();
    if length < 1e-6 {
        return None;
    }
    let last = samples[samples.len() - 1];
    let react = samples.iter().find(|s| s.1.abs() > 0.03 || s.2.abs() > 0.03).map_or(0.0, |s| s.0 - t_start);
    Some(Traj {
        endpoint: p[end],
        eff: (last.1.hypot(last.2) / length).min(1.0),
        corrections: corrections as f64,
        settle: (t_hit - (t_start + end as f64 * STEP)).max(0.0),
        ballistic: (end as f64 * STEP - react).max(0.0),
        react,
    })
}

/// Réduit une trajectoire à 24 points pour la garder et la dessiner.
fn thin_path(samples: &[(f64, f64, f64)]) -> Vec<[f32; 2]> {
    const N: usize = 24;
    if samples.len() < 2 {
        return Vec::new();
    }
    (0..N).map(|i| samples[i * (samples.len() - 1) / (N - 1)]).map(|s| [s.1 as f32, s.2 as f32]).collect()
}

fn draw_crosshair(painter: &egui::Painter, c: Pos2, x: &Crosshair) {
    let rgb = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    let color = rgb(x.color);
    let thick = x.thickness as f32;
    let passes: &[(f32, Color32)] = if x.outline { &[(2.0, Color32::BLACK), (0.0, color)] } else { &[(0.0, color)] };
    for &(grow, col) in passes {
        for a in x.arms() {
            painter.line_segment([c + egui::vec2(a[0], a[1]), c + egui::vec2(a[2], a[3])], Stroke::new(thick + grow, col));
        }
        if let Some(r) = x.circle_radius() {
            painter.circle_stroke(c, r, Stroke::new(thick + grow, col));
        }
        if x.has_dot() {
            painter.circle_filled(c, x.dot as f32 + grow / 2.0, col);
        }
    }
}

fn set_grab(ctx: &egui::Context, on: bool) {
    let grab = if on { egui::CursorGrab::Confined } else { egui::CursorGrab::None };
    ctx.send_viewport_cmd(egui::ViewportCommand::CursorGrab(grab));
    ctx.send_viewport_cmd(egui::ViewportCommand::CursorVisible(!on));
}

impl Game {
    pub fn new(ctx: &egui::Context, cfg: Config, cm: f64, seed: u64) -> Self {
        let now = ctx.input(|i| i.time);
        if !cfg.selftest {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            set_grab(ctx, true);
        }
        let mut g = Game {
            cfg,
            idx: 0,
            cm: 0.0,
            rad_per_count: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            phase: Phase::Countdown,
            t0: now,
            last_now: now,
            paused: false,
            target: None,
            hits: Vec::new(),
            clicks: 0,
            track: Track::default(),
            summary: Vec::new(),
            next_cm: None,
            rng: Rng::new(seed),
            segs: room(),
            aspect: 16.0 / 9.0,
            texts: Texts::default(),
        };
        g.set_sens(cm);
        g
    }

    /// À appeler en quittant le jeu : rend la souris et la fenêtre.
    pub fn release(ctx: &egui::Context) {
        set_grab(ctx, false);
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    }

    /// Termine la session après le bloc en cours (résultat déjà assez précis).
    pub fn end_session(&mut self) {
        self.phase = Phase::Finished;
        self.summary.push(tr("Résultat stable : la session s'arrête plus tôt que prévu.").into());
    }

    fn set_sens(&mut self, cm: f64) {
        self.cm = cm;
        self.rad_per_count = 2.0 * PI / (cm / 2.54 * self.cfg.dpi);
    }

    fn start_block(&mut self, cm: f64, now: f64) {
        self.idx += 1;
        self.set_sens(cm);
        self.restart_block(now);
    }

    fn restart_block(&mut self, now: f64) {
        self.phase = Phase::Countdown;
        self.t0 = now;
        self.target = None;
        self.hits.clear();
        self.clicks = 0;
    }

    fn pause(&mut self, ctx: &egui::Context) {
        self.paused = true;
        set_grab(ctx, false);
    }

    fn resume(&mut self, ctx: &egui::Context, now: f64) {
        self.paused = false;
        set_grab(ctx, true);
        if !matches!(self.phase, Phase::Between | Phase::Finished) {
            self.restart_block(now);
        }
    }

    pub fn frame(&mut self, ctx: &egui::Context) -> Outcome {
        let (events, now, focused) = ctx.input(|i| (i.events.clone(), i.time, i.focused));
        let dt = (now - self.last_now).clamp(0.0, 0.1);
        self.last_now = now;
        let mut out = Outcome::Continue;

        if !focused && !self.paused && !self.cfg.selftest {
            self.pause(ctx);
        }
        for ev in &events {
            match ev {
                egui::Event::MouseMoved(d) if !self.paused => self.on_move(d.x as f64, d.y as f64, now),
                egui::Event::PointerButton { button: egui::PointerButton::Primary, pressed: true, .. } => {
                    if self.paused {
                        self.resume(ctx, now);
                    } else {
                        self.on_click(now);
                    }
                }
                egui::Event::Key { key, pressed: true, repeat: false, .. } => match key {
                    egui::Key::Escape if !self.paused => self.pause(ctx),
                    egui::Key::Q if self.paused => return Outcome::Quit,
                    egui::Key::Space if !self.paused => match self.phase {
                        Phase::Between if now - self.t0 > 0.5 => {
                            if let Some(cm) = self.next_cm.take() {
                                self.start_block(cm, now);
                            }
                        }
                        Phase::Finished if now - self.t0 > 0.5 => return Outcome::Quit,
                        _ => {}
                    },
                    _ => {}
                },
                _ => {}
            }
        }
        if !self.paused {
            if let Some(b) = self.update(now, dt) {
                out = Outcome::BlockDone(b);
            }
        }
        self.draw(ctx, now);
        ctx.set_cursor_icon(if self.paused { egui::CursorIcon::Default } else { egui::CursorIcon::None });
        ctx.request_repaint();
        out
    }

    fn on_move(&mut self, dx: f64, dy: f64, now: f64) {
        self.yaw += dx * self.rad_per_count;
        self.pitch = (self.pitch - dy * self.rad_per_count).clamp(-1.48, 1.48);
        if let Some(t) = &mut self.target {
            let (ay, ap) = (t.yaw - t.start_yaw, t.pitch - t.start_pitch);
            let (dx, dy, d2) = (self.yaw - t.start_yaw, self.pitch - t.start_pitch, ay * ay + ap * ap);
            let (p, q) = ((dx * ay + dy * ap) / d2, (dy * ay - dx * ap) / d2);
            match t.samples.last_mut() {
                Some(last) if last.0 == now => (last.1, last.2) = (p, q),
                _ => t.samples.push((now, p, q)),
            }
        }
    }

    fn on_click(&mut self, now: f64) {
        if !matches!(self.phase, Phase::Warmup | Phase::Flick) {
            return;
        }
        let Some(t) = &self.target else { return };
        let hit = dot(dir(self.yaw, self.pitch), t.dir) >= t.ang.cos();
        let counted = t.counted;
        if counted {
            self.clicks += 1;
        }
        if hit {
            if counted {
                let mt = (now - t.t0).max(1e-3);
                let id = (t.dist / (2.0 * t.ang) + 1.0).log2();
                let traj = analyze(&t.samples, now).filter(|a| (a.endpoint - 1.0).abs() < 1.0);
                self.hits.push(Hit { id, mt, traj, path: thin_path(&t.samples) });
            }
            self.spawn(now, counted);
        }
    }

    fn spawn(&mut self, now: f64, counted: bool) {
        let half_h = (self.cfg.fov_deg.to_radians() / 2.0).min(1.4);
        let half_v = (half_h.tan() / self.aspect).atan();
        let max_dyaw = 45f64.to_radians().min(half_h * 0.85);
        let max_dpitch = half_v * 0.8;
        let pitch_lim = 14f64.to_radians();
        let here = dir(self.yaw, self.pitch);
        let (mut ty, mut tp, mut dist) = (self.yaw + 0.26, 0.0, 0.26);
        for _ in 0..80 {
            let y = self.yaw + self.rng.range(-max_dyaw, max_dyaw);
            let p = self.rng.range(-pitch_lim, pitch_lim);
            if (p - self.pitch).abs() > max_dpitch {
                continue;
            }
            let d = dot(here, dir(y, p)).clamp(-1.0, 1.0).acos();
            if (6f64.to_radians()..=48f64.to_radians()).contains(&d) {
                (ty, tp, dist) = (y, p, d);
                break;
            }
        }
        self.target = Some(Target {
            yaw: ty,
            pitch: tp,
            dir: dir(ty, tp),
            ang: self.rng.range(0.9, 1.5).to_radians(),
            dist,
            t0: now,
            start_yaw: self.yaw,
            start_pitch: self.pitch,
            samples: vec![(now, 0.0, 0.0)],
            counted,
        });
    }

    fn begin_track(&mut self, now: f64) {
        self.target = None;
        self.track = Track {
            y0: self.yaw,
            p0: self.pitch.clamp(-0.15, 0.15),
            ph: [self.rng.range(0.0, 2.0 * PI), self.rng.range(0.0, 2.0 * PI), self.rng.range(0.0, 2.0 * PI)],
            ..Track::default()
        };
        self.track.yaw = self.track.y0;
        self.track.pitch = self.track.p0;
        self.phase = Phase::TrackIntro;
        self.t0 = now;
    }

    fn update_track(&mut self, tau: f64) {
        let tr = &mut self.track;
        let osc = |amp_deg: f64, w: f64, ph: f64| amp_deg.to_radians() * ((w * tau + ph).sin() - ph.sin());
        tr.yaw = tr.y0 + osc(18.0, 1.1, tr.ph[0]) + osc(9.0, 2.3, tr.ph[1]);
        tr.pitch = tr.p0 + osc(4.0, 0.9, tr.ph[2]);
        tr.err_now = dot(dir(self.yaw, self.pitch), dir(tr.yaw, tr.pitch)).clamp(-1.0, 1.0).acos();
        tr.on_now = tr.err_now <= TRACK_RADIUS;
    }

    fn update(&mut self, now: f64, dt: f64) -> Option<Block> {
        let t = now - self.t0;
        match self.phase {
            Phase::Countdown if t >= COUNTDOWN => {
                self.phase = Phase::Warmup;
                self.t0 = now;
                self.spawn(now, false);
            }
            Phase::Warmup if t >= WARMUP => {
                if self.cfg.do_flick {
                    self.phase = Phase::Flick;
                    self.t0 = now;
                    self.spawn(now, true);
                } else {
                    self.begin_track(now);
                }
            }
            Phase::Flick if t >= self.cfg.flick_dur => {
                if self.cfg.do_track {
                    self.begin_track(now);
                } else {
                    return Some(self.finish(now));
                }
            }
            Phase::TrackIntro => {
                self.update_track(0.0);
                if t >= TRACK_INTRO {
                    self.phase = Phase::Track;
                    self.t0 = now;
                }
            }
            Phase::Track => {
                self.update_track(t);
                if t > TRACK_LEAD {
                    self.track.total += dt;
                    self.track.err_sum += self.track.err_now * dt;
                    if self.track.on_now {
                        self.track.on += dt;
                    }
                }
                if t >= self.cfg.track_dur + TRACK_LEAD {
                    return Some(self.finish(now));
                }
            }
            _ => {}
        }
        None
    }

    fn finish(&mut self, now: f64) -> Block {
        self.target = None;
        let (mut tp, mut acc, mut bias) = (None, None, None);
        let (mut eff, mut corr, mut settle, mut react, mut ballistic) = (None, None, None, None, None);
        if self.cfg.do_flick {
            let sum_mt: f64 = self.hits.iter().map(|h| h.mt).sum();
            let sum_id: f64 = self.hits.iter().map(|h| h.id).sum();
            tp = Some(if sum_mt > 0.0 { sum_id / sum_mt } else { 0.0 });
            if self.clicks > 0 {
                acc = Some(self.hits.len() as f64 / self.clicks as f64);
            }
            let trajs: Vec<&Traj> = self.hits.iter().filter_map(|h| h.traj.as_ref()).collect();
            if trajs.len() >= 3 {
                let avg = |f: fn(&Traj) -> f64| trajs.iter().map(|t| f(t)).sum::<f64>() / trajs.len() as f64;
                bias = Some(avg(|t| t.endpoint - 1.0));
                eff = Some(avg(|t| t.eff));
                corr = Some(avg(|t| t.corrections));
                settle = Some(avg(|t| t.settle));
                react = Some(avg(|t| t.react));
                ballistic = Some(avg(|t| t.ballistic));
            }
        }
        let track_err =
            (self.cfg.do_track && self.track.total > 0.0).then(|| (self.track.err_sum / self.track.total).to_degrees());
        let track = (self.cfg.do_track && self.track.total > 0.0).then_some(self.track.on / self.track.total);

        self.summary.clear();
        if let Some(tp) = tp {
            let acc_txt = acc.map_or(String::from("-"), |a| format!("{:.0} %", a * 100.0));
            self.summary.push(trf(
                "Flicks : {0} cibles, {1} bits/s, précision {2}",
                &[(self.hits.len()).to_string(), format!("{:.2}", tp), (acc_txt).to_string()],
            ));
        }
        if let (Some(e), Some(c)) = (eff, corr) {
            self.summary.push(trf(
                "Trajectoires : {0} % de rectitude, {1} correction(s) par cible",
                &[format!("{:.0}", e * 100.0), format!("{:.1}", c)],
            ));
        }
        if let Some(tr) = track {
            self.summary.push(trf("Suivi : {0} % du temps sur la cible", &[format!("{:.0}", tr * 100.0)]));
        }
        self.phase = if self.idx + 1 >= self.cfg.n_blocks { Phase::Finished } else { Phase::Between };
        self.t0 = now;
        Block {
            session: self.cfg.session,
            order: self.idx,
            cm: self.cm,
            dpi: self.cfg.dpi,
            fov: self.cfg.fov_deg,
            tp,
            acc,
            hits: self.hits.len() as u32,
            track,
            bias,
            eff,
            corr,
            settle,
            react,
            ballistic,
            track_err,
            paths: self.hits.iter().filter(|h| h.path.len() > 1).map(|h| h.path.clone()).collect(),
        }
    }

    // ---------- rendu ----------

    fn to_cam(&self, p: [f64; 3]) -> [f64; 3] {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let x = p[0] * cy - p[2] * sy;
        let z1 = p[0] * sy + p[2] * cy;
        [x, p[1] * cp - z1 * sp, p[1] * sp + z1 * cp]
    }

    fn draw(&mut self, ctx: &egui::Context, now: f64) {
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG)).show(ctx, |ui| {
            let rect = ui.max_rect();
            self.aspect = (rect.width() / rect.height().max(1.0)) as f64;
            let painter = ui.painter_at(rect);
            let c = rect.center();
            let f = (rect.width() as f64 / 2.0) / (self.cfg.fov_deg.to_radians() / 2.0).min(1.4).tan();
            let px = |v: [f64; 3]| Pos2::new(c.x + (f * v[0] / v[2]) as f32, c.y - (f * v[1] / v[2]) as f32);

            // salle
            const NEAR: f64 = 0.05;
            let stroke = Stroke::new(1.0_f32, GRID);
            for s in &self.segs {
                let (mut a, mut b) = (self.to_cam(s[0]), self.to_cam(s[1]));
                if a[2] < NEAR && b[2] < NEAR {
                    continue;
                }
                if a[2] < NEAR {
                    std::mem::swap(&mut a, &mut b);
                }
                if b[2] < NEAR {
                    let k = (a[2] - NEAR) / (a[2] - b[2]);
                    b = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, NEAR];
                }
                painter.line_segment([px(a), px(b)], stroke);
            }

            // cible
            let ball = |d: [f64; 3], ang: f64, col: Color32| {
                let v = self.to_cam(d);
                if v[2] > 0.05 {
                    let r = (f * ang.tan() / v[2]) as f32;
                    painter.circle_filled(px(v), r.max(2.0), col);
                }
            };
            if let Some(t) = &self.target {
                let col = if t.counted { TARGET } else { Color32::from_rgb(150, 160, 180) };
                ball(t.dir, t.ang, col);
            }
            if matches!(self.phase, Phase::TrackIntro | Phase::Track) {
                let col = if self.track.on_now { ON_TARGET } else { TARGET };
                ball(dir(self.track.yaw, self.track.pitch), TRACK_RADIUS, col);
            }

            draw_crosshair(&painter, c, &self.cfg.crosshair);

            self.draw_hud(&painter, rect, now);
        });
    }

    fn draw_hud(&mut self, painter: &egui::Painter, rect: Rect, now: f64) {
        let c = rect.center();
        // lisible aussi en 1440p et au-delà
        let k = (rect.height() / 900.0).clamp(1.0, 2.2);
        let t = now - self.t0;
        let top = Pos2::new(c.x, rect.top() + 34.0 * k);
        // le cache de textes est sorti de `self` le temps du dessin
        let mut texts = std::mem::take(&mut self.texts);
        let mut text = |pos: Pos2, s: &str, size: f32, col: Color32| {
            texts.draw(painter, pos, Align2::CENTER_CENTER, s, size * k, col);
        };
        let (label, progress) = match self.phase {
            Phase::Countdown => ("", None),
            Phase::Warmup => (tr("Échauffement (non compté) : cliquez sur les cibles"), Some(t / WARMUP)),
            Phase::Flick => (tr("Flicks : touchez les cibles le plus vite possible"), Some(t / self.cfg.flick_dur)),
            Phase::TrackIntro => (tr("Suivi : placez le viseur sur la cible"), None),
            Phase::Track => (tr("Suivi : gardez le viseur sur la cible"), Some(t / (self.cfg.track_dur + TRACK_LEAD))),
            Phase::Between | Phase::Finished => ("", None),
        };
        if !label.is_empty() {
            text(top, label, 20.0, TEXT);
        }
        let counter = trf("Bloc {0} / {1}", &[(self.idx + 1).to_string(), (self.cfg.n_blocks).to_string()]);
        text(rect.left_top() + egui::vec2(90.0 * k, 28.0 * k), &counter, 16.0, DIM);
        if let Some(p) = progress {
            let w = 320.0 * k;
            let bar = Rect::from_min_size(Pos2::new(c.x - w / 2.0, top.y + 22.0 * k), egui::vec2(w, 5.0));
            painter.rect_filled(bar, 2.0, Color32::from_rgb(40, 48, 62));
            let mut fill = bar;
            fill.set_width(w * p.clamp(0.0, 1.0) as f32);
            painter.rect_filled(fill, 2.0, Color32::from_rgb(110, 170, 255));
        }
        let mid = |dy: f32| Pos2::new(c.x, c.y + dy * k);
        match self.phase {
            Phase::Countdown => {
                text(
                    mid(-110.0),
                    &trf("Bloc {0} / {1}", &[(self.idx + 1).to_string(), (self.cfg.n_blocks).to_string()]),
                    40.0,
                    TEXT,
                );
                text(mid(-66.0), tr("Nouvelle sensibilité : bougez la souris pour la sentir"), 20.0, DIM);
                text(mid(70.0), &format!("{}", (COUNTDOWN - t).ceil().max(1.0) as i32), 44.0, TEXT);
            }
            Phase::Between | Phase::Finished => {
                let title = if self.phase == Phase::Finished { tr("Session terminée") } else { tr("Bloc terminé") };
                text(mid(-120.0), title, 38.0, TEXT);
                for (i, line) in self.summary.iter().enumerate() {
                    text(mid(-70.0 + 28.0 * i as f32), line, 20.0, DIM);
                }
                let hint = if self.phase == Phase::Finished {
                    tr("Espace : voir les résultats")
                } else {
                    tr("Espace : bloc suivant    ·    Échap : pause")
                };
                text(mid(70.0), hint, 22.0, TEXT);
            }
            _ => {}
        }
        if self.paused {
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(190));
            text(mid(-30.0), tr("Pause"), 40.0, TEXT);
            text(mid(20.0), tr("Clic gauche : reprendre (le bloc en cours recommence)"), 20.0, TEXT);
            text(mid(52.0), tr("Q : quitter la session (les blocs terminés sont conservés)"), 20.0, DIM);
        }
        self.texts = texts;
    }
}

#[cfg(test)]
mod tests {
    use super::analyze;

    /// Mouvement en deux temps : un premier jet jusqu'à `first`, une pause, puis une correction jusqu'à 1.
    /// `wobble` ajoute un écart latéral pendant le premier jet (trajectoire courbe).
    fn two_stage(first: f64, wobble: f64) -> Vec<(f64, f64, f64)> {
        let mut s = Vec::new();
        for i in 0..=300 {
            let t = i as f64 * 0.001;
            let (p, q) = if t < 0.12 {
                let u = t / 0.12;
                (first * u * u * (3.0 - 2.0 * u), wobble * (std::f64::consts::PI * u).sin())
            } else if t < 0.2 {
                (first, 0.0)
            } else {
                let u = ((t - 0.2) / 0.08).min(1.0);
                (first + (1.0 - first) * u, 0.0)
            };
            s.push((t, p, q));
        }
        s
    }

    #[test]
    fn detects_overshoot_and_undershoot() {
        let over = analyze(&two_stage(1.2, 0.0), 0.3).unwrap();
        let under = analyze(&two_stage(0.8, 0.0), 0.3).unwrap();
        assert!((over.endpoint - 1.2).abs() < 0.05, "dépassement mal mesuré : {}", over.endpoint);
        assert!((under.endpoint - 0.8).abs() < 0.05, "mouvement court mal mesuré : {}", under.endpoint);
        assert_eq!(over.corrections, 1.0);
        assert!(over.settle > 0.1 && over.settle < 0.2, "stabilisation : {}", over.settle);
        assert!(over.ballistic > 0.08 && over.ballistic < 0.14, "premier mouvement : {}", over.ballistic);
    }

    #[test]
    fn measures_path_straightness() {
        // aller au-delà de la cible puis revenir : chemin 1,2 + 0,2 pour un déplacement utile de 1
        let over = analyze(&two_stage(1.2, 0.0), 0.3).unwrap();
        assert!((over.eff - 1.0 / 1.4).abs() < 0.02, "rectitude : {}", over.eff);
        let straight = analyze(&two_stage(1.0, 0.0), 0.3).unwrap();
        let curved = analyze(&two_stage(1.0, 0.25), 0.3).unwrap();
        assert!(straight.eff > 0.99 && straight.corrections == 0.0);
        assert!(curved.eff < 0.92, "une trajectoire courbe doit être moins directe : {}", curved.eff);
    }
}
