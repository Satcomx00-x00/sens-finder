//! Dessin sur canevas : courbes, trajectoires, viseur, évolution.

use super::theme::*;
use crate::crosshair::Crosshair;
use crate::i18n::{tr, trf};
use crate::optimizer::{Rec, TimeModel};
use gpui_kit::*;

pub(super) fn pt(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

pub(super) fn stroke(window: &mut Window, pts: &[(f32, f32)], width: f32, color: Hsla) {
    if pts.len() < 2 {
        return;
    }
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(pt(pts[0].0, pts[0].1));
    for p in &pts[1..] {
        b.line_to(pt(p.0, p.1));
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

pub(super) fn polygon(window: &mut Window, pts: &[(f32, f32)], color: Hsla) {
    if pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill();
    b.move_to(pt(pts[0].0, pts[0].1));
    for p in &pts[1..] {
        b.line_to(pt(p.0, p.1));
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

pub(super) fn rect(window: &mut Window, x0: f32, y0: f32, x1: f32, y1: f32, color: Hsla) {
    window.paint_quad(fill(Bounds { origin: pt(x0, y0), size: size(px(x1 - x0), px(y1 - y0)) }, color));
}

pub(super) fn circle_points(x: f32, y: f32, r: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|i| i as f32 / n as f32 * std::f32::consts::TAU).map(|a| (x + r * a.cos(), y + r * a.sin())).collect()
}

pub(super) fn dot(window: &mut Window, x: f32, y: f32, r: f32, color: Hsla) {
    polygon(window, &circle_points(x, y, r, 14), color);
}

pub(super) fn ring(window: &mut Window, x: f32, y: f32, r: f32, width: f32, color: Hsla) {
    let mut pts = circle_points(x, y, r, 28);
    pts.push(pts[0]);
    stroke(window, &pts, width, color);
}

/// Texte ancré : `ax` et `ay` valent 0 (début), 0,5 (centre) ou 1 (fin).
#[allow(clippy::too_many_arguments)]
pub(super) fn label(
    window: &mut Window,
    cx: &mut App,
    text: String,
    x: f32,
    y: f32,
    font_size: f32,
    color: Hsla,
    ax: f32,
    ay: f32,
) {
    let text: SharedString = text.into();
    let run = TextRun { len: text.len(), font: window.text_style().font(), color, ..Default::default() };
    let line = window.text_system().shape_line(text, px(font_size), &[run], None);
    let width: f32 = line.width().into();
    let height = font_size * 1.3;
    let _ = line.paint(pt(x - width * ax, y - height * ay), px(height), TextAlign::Left, None, window, cx);
}

/// Position de la souris si elle est sur le graphique ; redessine tant qu'elle y bouge.
pub(super) fn hover(b: Bounds<Pixels>, window: &mut Window) -> Option<(f32, f32)> {
    let was = b.contains(&window.mouse_position());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, _| {
        if phase == DispatchPhase::Bubble && (was || b.contains(&e.position)) {
            window.refresh();
        }
    });
    let p = window.mouse_position();
    was.then(|| (p.x.into(), p.y.into()))
}

/// Bulle d'information près du point (x, y), maintenue dans le graphique.
/// La première ligne est mise en avant.
pub(super) fn tooltip(b: Bounds<Pixels>, window: &mut Window, cx: &mut App, x: f32, y: f32, lines: &[String]) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let font = window.text_style().font();
    let width = lines
        .iter()
        .map(|line| {
            let text: SharedString = line.clone().into();
            let run = TextRun { len: text.len(), font: font.clone(), color: c(pal().text), ..Default::default() };
            f32::from(window.text_system().shape_line(text, px(12.0), &[run], None).width())
        })
        .fold(0.0, f32::max)
        + 18.0;
    let height = lines.len() as f32 * 17.0 + 10.0;
    let left = if x + 14.0 + width > ox + w { x - 14.0 - width } else { x + 14.0 }.max(ox);
    let top = (y - height / 2.0).clamp(oy, (oy + h - height).max(oy));
    window.paint_quad(
        fill(Bounds { origin: pt(left, top), size: size(px(width), px(height)) }, c(pal().chrome))
            .corner_radii(px(6.))
            .border_widths(px(1.))
            .border_color(c(pal().border)),
    );
    for (i, line) in lines.iter().enumerate() {
        let color = if i == 0 { pal().text } else { pal().muted };
        label(window, cx, line.clone(), left + 9.0, top + 5.0 + i as f32 * 17.0, 12.0, c(color), 0.0, 0.0);
    }
}

/// Valeur de la courbe `ys` à la sensibilité `cm` (grille croissante).
fn at_grid(grid: &[f64], ys: &[f64], cm: f64) -> f64 {
    let i = grid.partition_point(|&g| g < cm).clamp(1, grid.len() - 1);
    let t = ((cm - grid[i - 1]) / (grid[i] - grid[i - 1])).clamp(0.0, 1.0);
    ys[i - 1] + (ys[i] - ys[i - 1]) * t
}

/// Aperçu du viseur au centre, à l'échelle de l'écran de test.
pub(super) fn paint_crosshair(b: Bounds<Pixels>, x: &Crosshair, window: &mut Window) {
    paint_crosshair_on(b, x, 0x0E121A, 1.0, window);
}

pub(super) fn paint_crosshair_on(b: Bounds<Pixels>, x: &Crosshair, background: u32, zoom: f32, window: &mut Window) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    window.paint_quad(fill(b, c(background)).corner_radii(px(4.)));
    let (cx_, cy_) = (ox + w / 2.0, oy + h / 2.0);
    let thick = x.thickness as f32 * zoom;
    let color = c(x.color);
    let passes: &[(f32, Hsla)] = if x.outline { &[(2.0, c(0x000000)), (0.0, color)] } else { &[(0.0, color)] };
    for &(grow, col) in passes {
        let grow = grow * zoom;
        for a in x.arms() {
            let a = a.map(|v| v * zoom);
            stroke(window, &[(cx_ + a[0], cy_ + a[1]), (cx_ + a[2], cy_ + a[3])], thick + grow, col);
        }
        if let Some(r) = x.circle_radius() {
            ring(window, cx_, cy_, r * zoom, thick + grow, col);
        }
        if x.has_dot() {
            dot(window, cx_, cy_, x.dot as f32 * zoom + grow / 2.0, col);
        }
    }
}

/// Courbe de performance estimée, bande d'incertitude, blocs mesurés et recommandation.
pub(super) fn paint_chart(b: Bounds<Pixels>, rec: &Rec, current: Option<f64>, reveal: f32, window: &mut Window, cx: &mut App) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let (l, t, r, bt) = (ox + 46.0, oy + 10.0, ox + w - 12.0, oy + h - 28.0);
    let n = rec.grid.len();
    if n < 2 {
        return;
    }
    let (x0, x1) = (rec.grid[0].ln(), rec.grid[n - 1].ln());
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        y0 = y0.min(rec.mu[i] - 1.28 * rec.sd[i]);
        y1 = y1.max(rec.mu[i] + 1.28 * rec.sd[i]);
    }
    for p in &rec.points {
        y0 = y0.min(p.1);
        y1 = y1.max(p.1);
    }
    let pad = (y1 - y0).max(0.05) * 0.08;
    (y0, y1) = (y0 - pad, y1 + pad);
    let sx = |cm: f64| l + ((cm.ln() - x0) / (x1 - x0)) as f32 * (r - l);
    let sy = |v: f64| bt - ((v - y0) / (y1 - y0)) as f32 * (bt - t);
    let (grid, axis, accent) = (c(pal().border), c(pal().muted), c(pal().accent));

    for tick in [6.0, 8.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 150.0, 200.0] {
        if tick >= rec.grid[0] * 0.999 && tick <= rec.grid[n - 1] * 1.001 {
            let x = sx(tick);
            stroke(window, &[(x, t), (x, bt)], 1.0, grid);
            label(window, cx, format!("{tick:.0}"), x, bt + 4.0, 12.0, axis, 0.5, 0.0);
        }
    }
    label(window, cx, tr("cm pour 360°").into(), r, oy + h, 12.0, axis, 1.0, 1.0);
    let step = if y1 - y0 > 0.8 {
        0.2
    } else if y1 - y0 > 0.4 {
        0.1
    } else {
        0.05
    };
    let mut v = (y0 / step).ceil() * step;
    while v <= y1 {
        stroke(window, &[(l, sy(v)), (r, sy(v))], 1.0, grid);
        label(window, cx, format!("{v:.2}"), l - 6.0, sy(v), 12.0, axis, 1.0, 0.5);
        v += step;
    }

    // intervalle sur l'optimum, puis bande d'incertitude
    rect(window, sx(rec.lo), t, sx(rec.hi), bt, accent.opacity(0.10));
    let mut band: Vec<(f32, f32)> = (0..n).map(|i| (sx(rec.grid[i]), sy(rec.mu[i] + 1.28 * rec.sd[i]))).collect();
    band.extend((0..n).rev().map(|i| (sx(rec.grid[i]), sy(rec.mu[i] - 1.28 * rec.sd[i]))));
    polygon(window, &band, accent.opacity(0.22 * reveal));
    let shown = ((n as f32 * reveal).ceil() as usize).clamp(2, n);
    let mean: Vec<(f32, f32)> = (0..shown).map(|i| (sx(rec.grid[i]), sy(rec.mu[i]))).collect();
    stroke(window, &mean, 2.0, accent);

    if let Some(cur) = current.filter(|cur| *cur >= rec.grid[0] && *cur <= rec.grid[n - 1]) {
        let (x, mut y) = (sx(cur), t);
        while y < bt {
            stroke(window, &[(x, y), (x, (y + 5.0).min(bt))], 1.0, axis);
            y += 9.0;
        }
    }
    stroke(window, &[(sx(rec.cm), t), (sx(rec.cm), bt)], 1.5, accent);
    for p in &rec.points {
        if p.0 >= rec.grid[0] * 0.999 && p.0 <= rec.grid[n - 1] * 1.001 {
            dot(window, sx(p.0), sy(p.1), 3.5 * reveal, c(pal().point));
        }
    }

    if let Some((mx, my)) = hover(b, window).filter(|&(mx, _)| mx >= l && mx <= r) {
        let near = rec
            .points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.0 >= rec.grid[0] * 0.999 && p.0 <= rec.grid[n - 1] * 1.001)
            .map(|(i, p)| (i, p, (sx(p.0) - mx).hypot(sy(p.1) - my)))
            .filter(|(_, _, d)| *d < 12.0)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let best = at_grid(&rec.grid, &rec.mu, rec.cm);
        if let Some((i, p, _)) = near {
            ring(window, sx(p.0), sy(p.1), 7.0, 1.5, c(pal().point));
            let lines = [
                trf("Bloc {0}", &[(i + 1).to_string()]),
                format!("{:.1} cm / 360°", p.0),
                trf("score {0}", &[format!("{:.2}", p.1)]),
            ];
            tooltip(b, window, cx, sx(p.0), sy(p.1), &lines);
        } else {
            let cm = rec.grid[0] * (rec.grid[n - 1] / rec.grid[0]).powf(((mx - l) / (r - l)) as f64);
            let v = at_grid(&rec.grid, &rec.mu, cm);
            stroke(window, &[(mx, t), (mx, bt)], 1.0, c(pal().text).opacity(0.35));
            ring(window, mx, sy(v), 4.5, 2.0, accent);
            let lines = [format!("{cm:.1} cm / 360°"), trf("{0} % du maximum", &[format!("{:.0}", v / best * 100.0)])];
            tooltip(b, window, cx, mx, sy(v), &lines);
        }
    }
}

/// Durée du premier mouvement et des corrections selon la sensibilité : points mesurés,
/// courbes du modèle, et leur somme dont le minimum donne la sensibilité idéale.
pub(super) fn paint_time_chart(b: Bounds<Pixels>, pts: &[(f64, f64, f64)], m: &TimeModel, window: &mut Window, cx: &mut App) {
    if pts.is_empty() {
        return;
    }
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let (l, t, r, bt) = (ox + 46.0, oy + 8.0, ox + w - 12.0, oy + h - 24.0);
    let lo = pts.iter().map(|p| p.0).fold(m.cm_star, f64::min) * 0.9;
    let hi = pts.iter().map(|p| p.0).fold(m.cm_star, f64::max) * 1.1;
    let y_max = pts.iter().map(|p| p.1 + p.2).fold(m.total(lo).max(m.total(hi)), f64::max) * 1.08;
    let sx = |cm: f64| l + ((cm / lo).ln() / (hi / lo).ln()) as f32 * (r - l);
    let sy = |v: f64| bt - (v / y_max).clamp(0.0, 1.0) as f32 * (bt - t);
    let (grid, axis) = (c(pal().border), c(pal().muted));
    for i in 0..=4 {
        let v = y_max * i as f64 / 4.0;
        stroke(window, &[(l, sy(v)), (r, sy(v))], 1.0, grid);
        label(window, cx, format!("{:.0}", v * 1000.0), l - 6.0, sy(v), 12.0, axis, 1.0, 0.5);
    }
    for tick in [6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 80.0, 120.0] {
        if tick >= lo && tick <= hi {
            label(window, cx, format!("{tick:.0}"), sx(tick), bt + 4.0, 12.0, axis, 0.5, 0.0);
        }
    }
    label(window, cx, tr("cm pour 360°").into(), r, oy + h, 12.0, axis, 1.0, 1.0);
    let curve = |f: &dyn Fn(f64) -> f64| -> Vec<(f32, f32)> {
        (0..=60).map(|i| lo * (hi / lo).powf(i as f64 / 60.0)).map(|cm| (sx(cm), sy(f(cm)))).collect()
    };
    stroke(window, &curve(&|cm| m.ballistic(cm)), 1.5, c(pal().ballistic));
    stroke(window, &curve(&|cm| m.correction(cm)), 1.5, c(pal().warn));
    stroke(window, &curve(&|cm| m.total(cm)), 2.0, c(pal().text));
    for p in pts {
        dot(window, sx(p.0), sy(p.1), 3.0, c(pal().ballistic));
        dot(window, sx(p.0), sy(p.2), 3.0, c(pal().warn));
    }
    stroke(window, &[(sx(m.cm_star), t), (sx(m.cm_star), bt)], 1.0, c(pal().text).opacity(0.5));
    if let Some((mx, _)) = hover(b, window).filter(|&(mx, _)| mx >= l && mx <= r) {
        let cm = lo * (hi / lo).powf(((mx - l) / (r - l)) as f64);
        stroke(window, &[(mx, t), (mx, bt)], 1.0, c(pal().text).opacity(0.35));
        ring(window, mx, sy(m.total(cm)), 4.5, 2.0, c(pal().text));
        let ms = |v: f64| format!("{:.0} ms", v * 1000.0);
        let lines = [
            format!("{cm:.1} cm / 360°"),
            format!("{} : {}", tr("Premier mouvement"), ms(m.ballistic(cm))),
            format!("{} : {}", tr("Corrections"), ms(m.correction(cm))),
            format!("Total : {}", ms(m.total(cm))),
        ];
        tooltip(b, window, cx, mx, sy(m.total(cm)), &lines);
    }
}

/// Trajectoires de flicks normalisées : départ en (0, 0), cible en (1, 0).
pub(super) fn paint_paths(b: Bounds<Pixels>, paths: &[Vec<[f32; 2]>], window: &mut Window, cx: &mut App) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    rect(window, ox, oy, ox + w, oy + h, c(pal().sunken));
    // même échelle sur les deux axes : l'axe horizontal couvre de -0,1 à 1,4
    let scale = w / 1.5;
    let (cy, half) = (oy + h / 2.0, h / 2.0);
    let at = |p: f32, q: f32| (ox + (p + 0.1).clamp(0.0, 1.5) * scale, cy - (q * scale).clamp(-half, half));
    stroke(window, &[at(-0.1, 0.0), at(1.4, 0.0)], 1.0, c(pal().border));
    let (tx, ty) = at(1.0, 0.0);
    ring(window, tx, ty, 0.07 * scale, 1.5, c(pal().point));
    let (sx, sy) = at(0.0, 0.0);
    dot(window, sx, sy, 3.0, c(pal().muted));
    if paths.is_empty() {
        label(window, cx, tr("pas encore de bloc").into(), ox + w / 2.0, cy - 16.0, 12.5, c(pal().muted), 0.5, 0.5);
    }
    for path in paths {
        let pts: Vec<(f32, f32)> = path.iter().map(|p| at(p[0], p[1])).collect();
        stroke(window, &pts, 1.2, c(pal().accent).opacity(0.45));
    }
}

/// Évolution d'une mesure au fil des sessions : une ligne et ses points.
pub(super) fn paint_trend(b: Bounds<Pixels>, values: &[f64], unit: &str, window: &mut Window, cx: &mut App) {
    if values.is_empty() {
        return;
    }
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let (l, t, r, bt) = (ox + 44.0, oy + 8.0, ox + w - 12.0, oy + h - 20.0);
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let pad = ((hi - lo) * 0.15).max(hi.abs() * 0.05).max(0.01);
    let (lo, hi) = (lo - pad, hi + pad);
    let sx = |i: usize| if values.len() == 1 { (l + r) / 2.0 } else { l + i as f32 / (values.len() - 1) as f32 * (r - l) };
    let sy = |v: f64| bt - ((v - lo) / (hi - lo)) as f32 * (bt - t);
    for k in 0..=2 {
        let v = lo + (hi - lo) * k as f64 / 2.0;
        stroke(window, &[(l, sy(v)), (r, sy(v))], 1.0, c(pal().border));
        label(window, cx, format!("{v:.1}{unit}"), l - 6.0, sy(v), 11.5, c(pal().muted), 1.0, 0.5);
    }
    let pts: Vec<(f32, f32)> = values.iter().enumerate().map(|(i, v)| (sx(i), sy(*v))).collect();
    stroke(window, &pts, 2.0, c(pal().accent));
    for (i, p) in pts.iter().enumerate() {
        dot(window, p.0, p.1, 3.5, c(pal().accent));
        if values.len() <= 12 {
            label(window, cx, format!("{}", i + 1), p.0, bt + 4.0, 11.0, c(pal().muted), 0.5, 0.0);
        }
    }
    if let Some((mx, _)) = hover(b, window) {
        let nearest = pts.iter().enumerate().min_by(|a, b| (a.1 .0 - mx).abs().total_cmp(&(b.1 .0 - mx).abs()));
        if let Some((i, p)) = nearest {
            stroke(window, &[(p.0, t), (p.0, bt)], 1.0, c(pal().text).opacity(0.3));
            ring(window, p.0, p.1, 6.5, 1.5, c(pal().accent));
            let lines = [format!("{:.2}{unit}", values[i]), trf("Session {0}", &[(i + 1).to_string()])];
            tooltip(b, window, cx, p.0, p.1, &lines);
        }
    }
}

/// Courbe miniature d'une tuile, sans axes.
pub(super) fn paint_spark(b: Bounds<Pixels>, values: &[f64], color: Hsla, window: &mut Window) {
    if values.len() < 2 {
        return;
    }
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let span = (values.iter().copied().fold(f64::NEG_INFINITY, f64::max) - lo).max(1e-9);
    let pts: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (ox + 3.0 + i as f32 / (values.len() - 1) as f32 * (w - 6.0), oy + h - 3.0 - ((v - lo) / span) as f32 * (h - 6.0))
        })
        .collect();
    stroke(window, &pts, 1.5, color);
    if let Some(last) = pts.last() {
        dot(window, last.0, last.1, 2.5, color);
    }
}

/// Règle des sensibilités : la plage testée en cm (échelle logarithmique), l'intervalle
/// probable, les blocs joués, la sensibilité actuelle et l'aiguille de la recommandation.
/// `reveal` va de 0 à 1 pendant l'arrivée de l'aiguille.
pub(super) fn paint_ruler(b: Bounds<Pixels>, rec: &Rec, current: Option<f64>, reveal: f32, window: &mut Window, cx: &mut App) {
    let n = rec.grid.len();
    if n < 2 {
        return;
    }
    let (ox, oy, w): (f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into());
    let (l, r, base) = (ox + 10.0, ox + w - 10.0, oy + 62.0);
    let top = base - 32.0;
    let (lo, hi) = (rec.grid[0], rec.grid[n - 1]);
    let sx = |cm: f64| l + ((cm / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0) as f32 * (r - l);
    let p = pal();

    let needle = l + (sx(rec.cm) - l) * reveal;
    window.paint_quad(fill(Bounds { origin: pt(l, top), size: size(px(r - l), px(32.0)) }, c(p.sunken)).corner_radii(px(3.)));
    // densité de probabilité : plus la courbe est haute, plus la bande est intense
    let best = rec.mu.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let worst = rec.mu.iter().copied().fold(f64::INFINITY, f64::min);
    for i in 0..n - 1 {
        let q = ((rec.mu[i] - worst) / (best - worst).max(1e-9)) as f32;
        rect(window, sx(rec.grid[i]), base - 5.0, sx(rec.grid[i + 1]) + 0.5, base, c(p.accent).opacity(q * q * 0.8 * reveal));
    }
    rect(
        window,
        needle + (sx(rec.lo) - needle) * reveal,
        top,
        needle + (sx(rec.hi) - needle) * reveal,
        base - 5.0,
        c(p.accent).opacity(0.22),
    );
    stroke(window, &[(l, base), (r, base)], 1.0, c(p.muted));
    // graduations : tous les centimètres jusqu'à 30, puis tous les 5
    let mut cm = lo.ceil();
    while cm <= hi {
        let v = cm as u32;
        let major = v % 10 == 0 || (v % 5 == 0 && v <= 30);
        if v <= 30 || v % 5 == 0 {
            let height = if major { 10.0 } else { 5.0 };
            stroke(window, &[(sx(cm), base), (sx(cm), base + height)], 1.0, c(p.muted));
            if major {
                label(window, cx, v.to_string(), sx(cm), base + 12.0, 11.0, c(p.muted), 0.5, 0.0);
            }
        }
        cm += 1.0;
    }
    for point in &rec.points {
        if point.0 >= lo && point.0 <= hi {
            stroke(window, &[(sx(point.0), base - 17.0), (sx(point.0), base - 8.0)], 2.0, c(p.point).opacity(reveal));
        }
    }
    if let Some(cur) = current.filter(|v| *v >= lo && *v <= hi) {
        ring(window, sx(cur), top + 8.0, 4.5, 1.5, c(p.text));
    }
    stroke(window, &[(needle, top - 8.0), (needle, base)], 2.5, c(p.accent));
    polygon(window, &[(needle - 7.0, top - 15.0), (needle + 7.0, top - 15.0), (needle, top - 4.0)], c(p.accent));

    if let Some((mx, _)) = hover(b, window).filter(|&(mx, _)| mx >= l - 4.0 && mx <= r + 4.0) {
        let mx = mx.clamp(l, r);
        let cm = lo * (hi / lo).powf(((mx - l) / (r - l)) as f64);
        stroke(window, &[(mx, top), (mx, base + 10.0)], 1.0, c(p.text).opacity(0.7));
        let perf = at_grid(&rec.grid, &rec.mu, cm) / at_grid(&rec.grid, &rec.mu, rec.cm);
        let near = rec.points.iter().filter(|pt| (sx(pt.0) - mx).abs() < 5.0).count();
        let mut lines = vec![format!("{cm:.1} cm / 360°"), trf("{0} % du maximum", &[format!("{:.0}", perf * 100.0)])];
        if near > 0 {
            lines.push(trf("{0} blocs mesurés", &[near.to_string()]));
        }
        tooltip(b, window, cx, mx, top, &lines);
    }
}
