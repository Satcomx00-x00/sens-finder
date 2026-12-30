//! Optimiseur de sensibilité : processus gaussien 1D sur ln(cm/360).
//!
//! Modèle : score(bloc) = f(ln cm) + pente · temps_dans_la_session + décalage_de_session + bruit
//!  - f : noyau RBF (la courbe que l'on cherche)
//!  - pente : échauffement / fatigue au fil d'une session
//!  - décalage : bon jour / mauvais jour
//!
//! Les prédictions ne gardent que f.

use serde::{Deserialize, Serialize};

/// Variance a priori de la pente intra-session.
const ST2: f64 = 0.3;
/// Variance a priori du décalage de session.
const SS2: f64 = 0.3;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Block {
    pub session: u64,
    pub order: u32,
    /// Sensibilité testée, en cm pour un tour complet.
    pub cm: f64,
    pub dpi: f64,
    pub fov: f64,
    /// Débit de Fitts des flicks (bits/s).
    pub tp: Option<f64>,
    /// Précision des clics (0..1).
    pub acc: Option<f64>,
    pub hits: u32,
    /// Fraction du temps sur la cible en suivi (0..1).
    pub track: Option<f64>,
    /// Biais du premier mouvement : >0 dépassement, <0 trop court (fraction de la distance).
    pub bias: Option<f64>,
    /// Rectitude des trajectoires : déplacement utile / chemin parcouru (1 = ligne droite).
    pub eff: Option<f64>,
    /// Nombre moyen de corrections par cible après le premier mouvement.
    pub corr: Option<f64>,
    /// Temps moyen entre la fin du premier mouvement et le clic (s).
    pub settle: Option<f64>,
    /// Temps de réaction moyen (s).
    pub react: Option<f64>,
    /// Durée moyenne du premier mouvement, du départ de la main à la fin du jet (s).
    pub ballistic: Option<f64>,
    /// Erreur angulaire moyenne en suivi (degrés).
    pub track_err: Option<f64>,
    /// Trajectoires normalisées de chaque flick : (avancement vers la cible, écart latéral),
    /// en fraction de la distance à parcourir. La cible est en (1, 0).
    pub paths: Vec<Vec<[f32; 2]>>,
}

#[derive(Clone, Copy)]
pub struct Weights {
    pub flick: f64,
    pub track: f64,
}

#[derive(Clone, Copy)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

/// Petit générateur xorshift64* : suffisant ici et sans dépendance.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn f64(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let r = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        (r >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.f64()
    }
    pub fn randn(&mut self) -> f64 {
        let u = self.f64().max(1e-12);
        let v = self.f64();
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

type Mat = Vec<Vec<f64>>;

fn chol(a: &Mat) -> Mat {
    let n = a.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..=i {
            let mut s = a[i][j];
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            l[i][j] = if i == j { s.max(1e-10).sqrt() } else { s / l[j][j] };
        }
    }
    l
}

fn fwd(l: &Mat, b: &[f64]) -> Vec<f64> {
    let n = l.len();
    let mut y = vec![0.0; n];
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i][k] * y[k];
        }
        y[i] = s / l[i][i];
    }
    y
}

fn bwd(l: &Mat, y: &[f64]) -> Vec<f64> {
    let n = l.len();
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut s = y[i];
        for k in i + 1..n {
            s -= l[k][i] * x[k];
        }
        x[i] = s / l[i][i];
    }
    x
}

fn mean(a: &[f64]) -> f64 {
    if a.is_empty() {
        0.0
    } else {
        a.iter().sum::<f64>() / a.len() as f64
    }
}

/// Part du score donnée à la qualité des trajectoires, quand elle a été enregistrée.
const W_TRAJ: f64 = 0.3;

/// Qualité de trajectoire d'un bloc, rapportée à la moyenne du joueur (1.0 = sa moyenne) :
/// rectitude, peu de corrections, stabilisation rapide, premier mouvement précis, suivi serré.
fn trajectory_quality(blocks: &[Block]) -> Vec<Option<f64>> {
    let avg = |f: fn(&Block) -> Option<f64>| mean(&blocks.iter().filter_map(f).collect::<Vec<_>>());
    let (m_eff, m_corr, m_settle) = (avg(|b| b.eff), avg(|b| b.corr), avg(|b| b.settle));
    let m_miss = avg(|b| b.bias.map(f64::abs));
    let m_err = avg(|b| b.track_err);
    blocks
        .iter()
        .map(|b| {
            let mut terms = Vec::new();
            if let Some(e) = b.eff {
                if m_eff > 0.0 {
                    terms.push(e / m_eff);
                }
            }
            if let Some(c) = b.corr {
                terms.push((1.0 + m_corr) / (1.0 + c));
            }
            if let Some(t) = b.settle {
                terms.push((m_settle + 0.05) / (t + 0.05));
            }
            if let (Some(x), true) = (b.bias, b.eff.is_some()) {
                terms.push((m_miss + 0.05) / (x.abs() + 0.05));
            }
            if let Some(e) = b.track_err {
                terms.push((m_err + 0.3) / (e + 0.3));
            }
            (!terms.is_empty()).then(|| (mean(&terms)).clamp(0.5, 1.6))
        })
        .collect()
}

/// Score composite par bloc : chaque métrique est divisée par sa moyenne
/// (1.0 = votre niveau moyen), puis pondérée. La qualité des trajectoires compte pour
/// `W_TRAJ` quand elle est disponible. `None` si inexploitable.
pub fn composite(blocks: &[Block], w: Weights) -> Vec<Option<f64>> {
    let traj = trajectory_quality(blocks);
    base_score(blocks, w)
        .into_iter()
        .zip(traj)
        .map(|(base, t)| match (base, t) {
            (Some(b), Some(t)) => Some((1.0 - W_TRAJ) * b + W_TRAJ * t),
            (b, _) => b,
        })
        .collect()
}

fn base_score(blocks: &[Block], w: Weights) -> Vec<Option<f64>> {
    let tps: Vec<f64> = blocks.iter().filter_map(|b| b.tp).collect();
    let trs: Vec<f64> = blocks.iter().filter_map(|b| b.track).collect();
    let (m_tp, m_tr) = (mean(&tps), mean(&trs));
    blocks
        .iter()
        .map(|b| {
            let (mut num, mut den) = (0.0, 0.0);
            if let Some(tp) = b.tp {
                if w.flick > 0.0 && m_tp > 0.0 {
                    num += w.flick * tp / m_tp;
                    den += w.flick;
                }
            }
            if let Some(tr) = b.track {
                if w.track > 0.0 && m_tr > 0.0 {
                    num += w.track * tr / m_tr;
                    den += w.track;
                }
            }
            (den > 0.0 && b.cm > 0.0).then_some(num / den)
        })
        .collect()
}

/// Modèle tiré des trajectoires : le temps pour atteindre une cible se décompose en
///  - un premier mouvement, d'autant plus long que la sensibilité est lente (la main
///    parcourt une distance proportionnelle aux cm pour 360°) : `a1 + b1·cm` ;
///  - des corrections, d'autant plus longues que la sensibilité est rapide (l'erreur
///    angulaire du premier jet est proportionnelle à 1/cm) : `a2 + b2/cm`.
///
/// La somme est minimale en `cm = sqrt(b2 / b1)`.
#[derive(Clone, Debug)]
pub struct TimeModel {
    pub a1: f64,
    pub b1: f64,
    pub a2: f64,
    pub b2: f64,
    /// Sensibilité qui minimise le temps total selon les trajectoires.
    pub cm_star: f64,
    pub n: usize,
}

impl TimeModel {
    pub fn ballistic(&self, cm: f64) -> f64 {
        self.a1 + self.b1 * cm
    }
    pub fn correction(&self, cm: f64) -> f64 {
        self.a2 + self.b2 / cm
    }
    pub fn total(&self, cm: f64) -> f64 {
        self.ballistic(cm) + self.correction(cm)
    }
}

/// Droite des moindres carrés y = a + b·x.
fn linreg(xs: &[f64], ys: &[f64]) -> Option<(f64, f64)> {
    let (mx, my) = (mean(xs), mean(ys));
    let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    if sxx < 1e-12 {
        return None;
    }
    let b = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum::<f64>() / sxx;
    Some((my - b * mx, b))
}

/// Ajuste le modèle des trajectoires. `None` tant qu'il n'y a pas assez de blocs, que les
/// sensibilités testées sont trop proches, ou que les données contredisent le modèle.
pub fn time_model(blocks: &[Block]) -> Option<TimeModel> {
    let pts: Vec<(f64, f64, f64)> =
        blocks.iter().filter(|b| b.cm > 0.0).filter_map(|b| Some((b.cm, b.ballistic?, b.settle?))).collect();
    if pts.len() < 5 {
        return None;
    }
    let cms: Vec<f64> = pts.iter().map(|p| p.0).collect();
    let (lo, hi) = cms.iter().fold((f64::INFINITY, 0.0f64), |(l, h), &c| (l.min(c), h.max(c)));
    if hi / lo < 1.5 {
        return None;
    }
    let (a1, b1) = linreg(&cms, &pts.iter().map(|p| p.1).collect::<Vec<_>>())?;
    let inv: Vec<f64> = cms.iter().map(|c| 1.0 / c).collect();
    let (a2, b2) = linreg(&inv, &pts.iter().map(|p| p.2).collect::<Vec<_>>())?;
    if !(b1 > 1e-6 && b2 > 1e-4) {
        return None;
    }
    Some(TimeModel { a1, b1, a2, b2, cm_star: (b2 / b1).sqrt(), n: pts.len() })
}

struct Data {
    /// Modèle des trajectoires servant de tendance a priori, et son poids ajusté sur les scores.
    tm: Option<TimeModel>,
    beta: f64,
    pm_mu: f64,
    pm_sd: f64,
    n: usize,
    mu: f64,
    sd: f64,
    xs: Vec<f64>,
    ys: Vec<f64>,
    ts: Vec<f64>,
    sess: Vec<u64>,
    raw: Vec<f64>,
}

fn prepare(blocks: &[Block], w: Weights) -> Data {
    let comp = composite(blocks, w);
    let rows: Vec<(&Block, f64)> = blocks.iter().zip(comp).filter_map(|(b, s)| s.map(|s| (b, s))).collect();
    let n = rows.len();
    let raw: Vec<f64> = rows.iter().map(|r| r.1).collect();
    let mu = mean(&raw);
    let var = raw.iter().map(|x| (x - mu) * (x - mu)).sum::<f64>();
    let mut sd = if n > 1 { (var / (n - 1) as f64).sqrt() } else { 1.0 };
    if sd.is_nan() || sd <= 1e-9 {
        sd = 1.0;
    }
    // temps centré dans chaque session
    let mut ts = vec![0.0; n];
    for i in 0..n {
        let s = rows[i].0.session;
        let total = rows.iter().filter(|r| r.0.session == s).count();
        let before = rows.iter().filter(|r| r.0.session == s && r.0.order < rows[i].0.order).count();
        ts[i] = if total > 1 { before as f64 / (total - 1) as f64 - 0.5 } else { 0.0 };
    }
    let xs: Vec<f64> = rows.iter().map(|r| r.0.cm.ln()).collect();
    let mut ys: Vec<f64> = raw.iter().map(|s| (s - mu) / sd).collect();
    // Tendance a priori : le modèle des trajectoires prédit où le temps total est minimal.
    // Le processus gaussien n'apprend plus que l'écart à cette tendance, ce qui demande
    // bien moins de blocs que d'apprendre toute la courbe.
    let tm = time_model(blocks);
    let (mut beta, mut pm_mu, mut pm_sd) = (0.0, 0.0, 1.0);
    if let Some(m) = &tm {
        let t: Vec<f64> = xs.iter().map(|x| -m.total(x.exp())).collect();
        pm_mu = mean(&t);
        let v = t.iter().map(|x| (x - pm_mu).powi(2)).sum::<f64>() / t.len().max(1) as f64;
        if v > 1e-12 {
            pm_sd = v.sqrt();
            let z: Vec<f64> = t.iter().map(|x| (x - pm_mu) / pm_sd).collect();
            let zz: f64 = z.iter().map(|x| x * x).sum();
            beta = (z.iter().zip(&ys).map(|(a, b)| a * b).sum::<f64>() / zz).clamp(0.0, 1.5);
            for (y, z) in ys.iter_mut().zip(&z) {
                *y -= beta * z;
            }
        }
    }
    Data { tm, beta, pm_mu, pm_sd, n, mu, sd, xs, ys, ts, sess: rows.iter().map(|r| r.0.session).collect(), raw }
}

impl Data {
    /// Tendance a priori (unités standardisées) à la sensibilité `ln_cm`.
    fn prior(&self, ln_cm: f64) -> f64 {
        match &self.tm {
            Some(m) if self.beta > 0.0 => (self.beta * (-m.total(ln_cm.exp()) - self.pm_mu) / self.pm_sd).clamp(-3.0, 3.0),
            _ => 0.0,
        }
    }
}

fn rbf(a: f64, b: f64, ell: f64) -> f64 {
    let d = (a - b) / ell;
    (-0.5 * d * d).exp()
}

struct Model {
    d: Data,
    l: Mat,
    alpha: Vec<f64>,
    ell: f64,
}

fn build(d: &Data, ell: f64, noise: f64) -> (Mat, Vec<f64>, f64) {
    let n = d.n;
    let mut k = vec![vec![0.0; n]; n];
    for i in 0..n {
        for j in 0..n {
            let mut v = rbf(d.xs[i], d.xs[j], ell) + ST2 * d.ts[i] * d.ts[j];
            if d.sess[i] == d.sess[j] {
                v += SS2;
            }
            if i == j {
                v += noise;
            }
            k[i][j] = v;
        }
    }
    let l = chol(&k);
    let alpha = bwd(&l, &fwd(&l, &d.ys));
    let ll: f64 = (0..n).map(|i| -0.5 * d.ys[i] * alpha[i] - l[i][i].ln()).sum();
    (l, alpha, ll)
}

fn fit(blocks: &[Block], w: Weights) -> Option<Model> {
    let d = prepare(blocks, w);
    if d.n == 0 {
        return None;
    }
    // Avec peu de points, la vraisemblance marginale n'est pas fiable : valeurs fixes.
    let (ells, noises): (&[f64], &[f64]) =
        if d.n < 6 { (&[0.45], &[0.5]) } else { (&[0.25, 0.35, 0.5, 0.7], &[0.15, 0.3, 0.5, 0.8, 1.2]) };
    let mut best: Option<(Mat, Vec<f64>, f64, f64)> = None;
    for &ell in ells {
        for &nz in noises {
            let (l, alpha, ll) = build(&d, ell, nz);
            if best.as_ref().is_none_or(|b| ll > b.2) {
                best = Some((l, alpha, ll, ell));
            }
        }
    }
    let (l, alpha, _, ell) = best?;
    Some(Model { d, l, alpha, ell })
}

/// Moyenne et covariance a posteriori de f sur une grille de ln(cm), en unités standardisées.
fn predict(m: &Model, gx: &[f64]) -> (Vec<f64>, Mat) {
    let g = gx.len();
    let mut mu = vec![0.0; g];
    let mut v: Mat = Vec::with_capacity(g);
    for a in 0..g {
        let ks: Vec<f64> = m.d.xs.iter().map(|&x| rbf(gx[a], x, m.ell)).collect();
        mu[a] = m.d.prior(gx[a]) + ks.iter().zip(&m.alpha).map(|(k, al)| k * al).sum::<f64>();
        v.push(fwd(&m.l, &ks));
    }
    let mut cov = vec![vec![0.0; g]; g];
    for a in 0..g {
        for b in 0..=a {
            let c = rbf(gx[a], gx[b], m.ell) - v[a].iter().zip(&v[b]).map(|(p, q)| p * q).sum::<f64>();
            cov[a][b] = c;
            cov[b][a] = c;
        }
    }
    (mu, cov)
}

fn log_grid(r: Range, m: usize) -> Vec<f64> {
    let (lo, hi) = (r.min.ln(), r.max.ln());
    (0..m).map(|i| lo + (hi - lo) * i as f64 / (m - 1) as f64).collect()
}

/// Tire une courbe a posteriori et renvoie l'indice de son maximum.
struct Sampler {
    mu: Vec<f64>,
    l: Mat,
}

impl Sampler {
    fn new(mu: Vec<f64>, mut cov: Mat) -> Self {
        for i in 0..cov.len() {
            cov[i][i] += 1e-6;
        }
        Sampler { mu, l: chol(&cov) }
    }
    fn argmax(&self, rng: &mut Rng) -> usize {
        let m = self.mu.len();
        let z: Vec<f64> = (0..m).map(|_| rng.randn()).collect();
        let (mut best, mut arg) = (f64::NEG_INFINITY, 0);
        for i in 0..m {
            let s = self.mu[i] + (0..=i).map(|k| self.l[i][k] * z[k]).sum::<f64>();
            if s > best {
                best = s;
                arg = i;
            }
        }
        arg
    }
}

/// Prochaine sensibilité (cm/360) à tester.
pub fn suggest(blocks: &[Block], w: Weights, range: Range, rng: &mut Rng) -> f64 {
    let (lo, hi) = (range.min.ln(), range.max.ln());
    let used: Vec<f64> = blocks.iter().filter(|b| b.cm > 0.0).map(|b| b.cm.ln()).collect();
    if used.is_empty() {
        return (lo + rng.range(0.3, 0.7) * (hi - lo)).exp();
    }
    let g = log_grid(range, 60);
    if used.len() < 5 {
        // phase d'exploration : point le plus éloigné de ceux déjà testés
        let (mut bi, mut bd) = (0, -1.0);
        for (i, &x) in g.iter().enumerate() {
            let dmin = used.iter().map(|u| (x - u).abs()).fold(f64::INFINITY, f64::min) + rng.f64() * 0.02;
            if dmin > bd {
                bd = dmin;
                bi = i;
            }
        }
        return g[bi].exp();
    }
    // échantillonnage de Thompson
    match fit(blocks, w) {
        Some(m) => {
            let (mu, cov) = predict(&m, &g);
            g[Sampler::new(mu, cov).argmax(rng)].exp()
        }
        None => rng.range(lo, hi).exp(),
    }
}

#[derive(Clone)]
pub struct Rec {
    /// Sensibilité recommandée (maximum de la courbe moyenne).
    pub cm: f64,
    /// Intervalle à 80 % sur la position de l'optimum.
    pub lo: f64,
    pub hi: f64,
    /// Probabilité que l'optimum soit à ±10 % de la recommandation.
    pub p_near: f64,
    pub n: usize,
    pub grid: Vec<f64>,
    pub mu: Vec<f64>,
    pub sd: Vec<f64>,
    /// (cm, score composite) de chaque bloc.
    pub points: Vec<(f64, f64)>,
}

pub fn recommend(blocks: &[Block], w: Weights, range: Range, rng: &mut Rng) -> Option<Rec> {
    let m = fit(blocks, w)?;
    if m.d.n < 3 {
        return None;
    }
    let g = log_grid(range, 80);
    let (mu, cov) = predict(&m, &g);
    let bi = (0..g.len()).max_by(|&a, &b| mu[a].total_cmp(&mu[b]))?;
    let sd: Vec<f64> = (0..g.len()).map(|i| cov[i][i].max(0.0).sqrt() * m.d.sd).collect();
    let mu_out: Vec<f64> = mu.iter().map(|v| v * m.d.sd + m.d.mu).collect();
    let sampler = Sampler::new(mu, cov);
    const N: usize = 1500;
    let mut args: Vec<f64> = (0..N).map(|_| g[sampler.argmax(rng)]).collect();
    let near = args.iter().filter(|a| (*a - g[bi]).abs() <= 1.1f64.ln()).count();
    args.sort_by(|a, b| a.total_cmp(b));
    Some(Rec {
        cm: g[bi].exp(),
        lo: args[N / 10].exp(),
        hi: args[N * 9 / 10].exp(),
        p_near: near as f64 / N as f64,
        n: m.d.n,
        grid: g.iter().map(|x| x.exp()).collect(),
        mu: mu_out,
        sd,
        points: m.d.xs.iter().zip(&m.d.raw).map(|(x, s)| (x.exp(), *s)).collect(),
    })
}

pub struct BiasFit {
    /// Pente du biais par unité de ln(cm).
    pub slope: f64,
    pub n: usize,
    /// cm/360 où le biais s'annule, si la tendance est exploitable.
    pub zero: Option<f64>,
    pub significant: bool,
    pub mean_bias: f64,
}

/// Biais de dépassement : régression linéaire biais ~ a + b·ln(cm).
pub fn bias_fit(blocks: &[Block]) -> Option<BiasFit> {
    let pts: Vec<(f64, f64)> = blocks.iter().filter(|b| b.cm > 0.0).filter_map(|b| b.bias.map(|v| (b.cm.ln(), v))).collect();
    let n = pts.len();
    if n < 6 {
        return None;
    }
    let mx = mean(&pts.iter().map(|p| p.0).collect::<Vec<_>>());
    let my = mean(&pts.iter().map(|p| p.1).collect::<Vec<_>>());
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx < 1e-9 {
        return None;
    }
    let b = sxy / sxx;
    let a = my - b * mx;
    let sse: f64 = pts.iter().map(|p| (p.1 - a - b * p.0).powi(2)).sum();
    let se = (sse / (n - 2) as f64 / sxx).sqrt();
    let significant = b.abs() > 2.0 * se;
    Some(BiasFit { slope: b, n, zero: (significant && b.abs() > 1e-9).then(|| (-a / b).exp()), significant, mean_bias: my })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Joueur simulé : l'optimiseur doit retrouver un optimum connu malgré le bruit,
    /// l'échauffement intra-session et les variations d'un jour à l'autre.
    #[test]
    fn finds_known_optimum() {
        let range = Range { min: 15.0, max: 70.0 };
        let w = Weights { flick: 0.6, track: 0.4 };
        let (mut sum_err, mut runs, mut covered) = (0.0, 0, 0);
        for true_cm in [22.0f64, 35.0, 50.0] {
            for seed in 1..=6u64 {
                let mut r = Rng::new(seed * 1000 + true_cm as u64);
                let mut blocks: Vec<Block> = Vec::new();
                for session in 1..=3u64 {
                    let day = 0.25 * r.randn();
                    for order in 0..10u32 {
                        let cm = suggest(&blocks, w, range, &mut r);
                        assert!(cm >= range.min * 0.999 && cm <= range.max * 1.001);
                        let d = (cm / true_cm).ln();
                        let warm = 0.3 * (order as f64 / 9.0 - 0.5);
                        blocks.push(Block {
                            session,
                            order,
                            cm,
                            dpi: 800.0,
                            fov: 103.0,
                            tp: Some((4.0 - 2.5 * d * d + warm + day + 0.3 * r.randn()).max(0.2)),
                            acc: Some(0.9),
                            hits: 20,
                            track: Some((0.6 - 0.35 * d * d + 0.05 * warm + 0.05 * r.randn()).max(0.05)),
                            bias: Some(-0.15 * d + 0.03 * r.randn()),
                            eff: Some((0.9 - 0.2 * d * d + 0.03 * r.randn()).clamp(0.3, 1.0)),
                            corr: Some((0.5 + 1.5 * d * d + 0.15 * r.randn()).max(0.0)),
                            // trajectoires cohérentes avec l'optimum : sqrt(b2 / b1) = true_cm
                            ballistic: Some((0.12 + 0.004 * cm + 0.012 * r.randn()).max(0.03)),
                            settle: Some((0.05 + 0.004 * true_cm * true_cm / cm + 0.012 * r.randn()).max(0.02)),
                            ..Default::default()
                        });
                    }
                }
                let rec = recommend(&blocks, w, range, &mut r).unwrap();
                let err = (rec.cm / true_cm).ln().abs();
                println!("vrai={true_cm} seed={seed} -> {:.1} [{:.0}-{:.0}]", rec.cm, rec.lo, rec.hi);
                sum_err += err;
                runs += 1;
                if true_cm >= rec.lo && true_cm <= rec.hi {
                    covered += 1;
                }
                let bf = bias_fit(&blocks).unwrap();
                let zero = bf.zero.expect("tendance du biais détectée");
                assert!((zero / true_cm).ln().abs() < 0.15, "point neutre {zero} loin de {true_cm}");
            }
        }
        // le modèle des trajectoires seul retrouve l'optimum
        let mut r = Rng::new(7);
        let blocks: Vec<Block> = (0..12)
            .map(|i| {
                let cm = 12.0 + 5.0 * i as f64;
                Block {
                    cm,
                    ballistic: Some(0.12 + 0.004 * cm + 0.008 * r.randn()),
                    settle: Some(0.05 + 0.004 * 30.0 * 30.0 / cm + 0.008 * r.randn()),
                    ..Default::default()
                }
            })
            .collect();
        let tm = time_model(&blocks).unwrap();
        assert!((tm.cm_star / 30.0).ln().abs() < 0.15, "modèle des trajectoires : {} au lieu de 30", tm.cm_star);
        assert!(time_model(&blocks[..3]).is_none());

        let mean_err = (sum_err / runs as f64).exp() - 1.0;
        println!("erreur moyenne {:.1} %, couverture {covered}/{runs}", mean_err * 100.0);
        assert!(mean_err < 0.12, "erreur moyenne trop élevée : {mean_err}");
        assert!(covered * 3 >= runs * 2, "intervalle à 80 % trop optimiste : {covered}/{runs}");
    }
}
