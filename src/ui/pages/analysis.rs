//! Analyse détaillée : courbe de performance, trajectoires, biais, conversions et blocs.

use crate::i18n::{tr, tr_dyn, trf};
use crate::optimizer::{Block, Rec};
use crate::state::GAMES;
use crate::ui::charts::*;
use crate::ui::motion;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::*;

impl SensView {
    pub(crate) fn analysis_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let s = &core.store.settings;
        let Some(rec) = &core.rec else { return self.onboarding(cx) };
        let mut out: Vec<AnyElement> = Vec::new();

        // courbe de performance
        let (data, current) = (rec.clone(), s.current_cm());
        out.push(
            card()
                .child(caption(tr("Performance selon la sensibilité")))
                .child(motion::progress("perf-curve", 800, move |t| {
                    let data = data.clone();
                    canvas(|b, _, _| b, move |_, b, window, cx| paint_chart(b, &data, current, t, window, cx))
                        .w_full()
                        .h(px(280.))
                }))
                .child(muted(
                    tr("Courbe : performance estimée (1.0 = votre moyenne). Bande : incertitude à 80 %. Points : blocs mesurés. Trait pointillé : votre sensibilité actuelle."),
                ))
                .into_any_element(),
        );

        out.push(self.trajectories(rec));

        let mut bias = card().child(caption(tr("Analyse de vos flicks")));
        bias = match &core.bias {
            Some(b) => {
                let dir = if b.mean_bias > 0.0 { tr("dépasse la cible") } else { tr("s'arrête avant la cible") };
                let trend = match b.zero {
                    Some(z) if z >= s.min_cm && z <= s.max_cm => trf(
                        "Ce biais dépend de la sensibilité et s'annule vers {0} cm pour 360° : un indice indépendant du score.",
                        &[format!("{:.0}", z)],
                    ),
                    _ if b.significant => trf(
                        "Le biais varie avec la sensibilité (pente {0}) mais ne s'annule pas dans la plage testée.",
                        &[format!("{:+.2}", b.slope)],
                    ),
                    _ => {
                        trf("Pas de lien net entre ce biais et la sensibilité pour l'instant ({0} blocs).", &[(b.n).to_string()])
                    }
                };
                bias.child(trf(
                    "En moyenne, votre premier mouvement {0} de {1} % de la distance.",
                    &[(dir).to_string(), format!("{:.0}", b.mean_bias.abs() * 100.0)],
                ))
                .child(muted(trend))
            }
            None => bias.child(muted(tr("Disponible à partir de 6 blocs avec flicks."))),
        };
        out.push(bias.into_any_element());

        // autres jeux
        let mut conv = card().child(caption(&trf("Équivalent dans d'autres jeux ({0} DPI)", &[format!("{:.0}", s.dpi)]))).child(
            row(vec![
                (tr("Jeu").into(), 290., false),
                (tr("Recommandée").into(), 120., false),
                (tr("Fourchette").into(), 200., false),
            ])
            .text_sm()
            .text_color(c(pal().muted)),
        );
        for (i, (name, yaw)) in GAMES.iter().copied().enumerate() {
            let f = |cm: f64| 360.0 * 2.54 / (cm * s.dpi * yaw);
            conv = conv.child(
                row(vec![
                    (tr_dyn(name), 290., false),
                    (format!("{:.3}", f(rec.cm)), 120., true),
                    (trf("{0} à {1}", &[format!("{:.3}", f(rec.hi)), format!("{:.3}", f(rec.lo))]), 200., false),
                ])
                .items_center()
                .hover(|s| s.bg(c(pal().hover)))
                .child(copy_button(("copy-conv", i), format!("{:.3}", f(rec.cm)))),
            );
        }
        out.push(conv.into_any_element());

        // blocs mesurés
        let n_blocks = core.store.blocks.len();
        let mut blocks = card().child(caption(&trf("{0} blocs mesurés", &[n_blocks.to_string()])));
        {
            let widths = [40., 70., 110., 90., 70., 70., 90., 100., 70.];
            let head = [
                "#",
                "cm/360",
                tr("Flicks (bits/s)"),
                tr("Précision"),
                tr("Suivi"),
                tr("Écart"),
                tr("Rectitude"),
                tr("Corrections"),
                tr("Score"),
            ];
            blocks = blocks.child(
                row(head.iter().zip(widths).map(|(h, w)| (h.to_string(), w, false)).collect())
                    .text_sm()
                    .text_color(c(pal().muted)),
            );
            for (i, b) in core.store.blocks.iter().enumerate().rev() {
                let cells = vec![
                    format!("{}", i + 1),
                    format!("{:.1}", b.cm),
                    b.tp.map_or("-".to_string(), |x| format!("{x:.2}")),
                    pct(b.acc),
                    pct(b.track),
                    b.bias.map_or("-".to_string(), |x| format!("{:+.0} %", x * 100.0)),
                    pct(b.eff),
                    b.corr.map_or("-".to_string(), |x| format!("{x:.1}")),
                    core.scores.get(i).copied().flatten().map_or("-".to_string(), |x| format!("{x:.2}")),
                ];
                blocks = blocks.child(
                    row(cells.into_iter().zip(widths).map(|(t, w)| (t, w, false)).collect())
                        .items_center()
                        .hover(|s| s.bg(c(pal().hover)))
                        .child(
                            act(("del", i), tr("Supprimer"), cx, move |v| {
                                if i < v.core.store.blocks.len() {
                                    v.core.store.blocks.remove(i);
                                    v.core.changed();
                                }
                            })
                            .xsmall()
                            .ghost(),
                        ),
                );
            }
        }
        out.push(blocks.into_any_element());
        out
    }

    fn trajectories(&self, rec: &Rec) -> AnyElement {
        let core = &self.core;
        let mut t = card().child(caption(tr("Trajectoires du viseur")));
        let with: Vec<&Block> = core.store.blocks.iter().filter(|b| b.eff.is_some()).collect();
        if with.is_empty() {
            return t
                .child(muted(
                    tr("Les trajectoires sont enregistrées à partir de la prochaine session. Elles guident alors la recherche : la durée du premier mouvement et celle des corrections indiquent où se trouve la meilleure sensibilité."),
                ))
                .into_any_element();
        }
        match &core.time_model {
            Some(m) => {
                t = t.child(
                    h_flex()
                        .items_end()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(22.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(pal().accent))
                                .child(format!("{:.1} cm", m.cm_star)),
                        )
                        .child(v_flex().child(tr("meilleure sensibilité d'après vos trajectoires")).child(muted(trf(
                            "là où premier mouvement + corrections prennent le moins de temps ({0} ms), sur {1} blocs",
                            &[format!("{:.0}", m.total(m.cm_star) * 1000.0), (m.n).to_string()],
                        )))),
                );
                t = if (m.cm_star / rec.cm).ln().abs() < 1.15f64.ln() {
                    t.child(colored(
                        tr("Les trajectoires et le score désignent la même zone : la recommandation est solide."),
                        pal().good,
                    ))
                } else {
                    t.child(muted(
                        tr("Cette estimation sert de point de départ au modèle, qui la corrige ensuite avec vos scores réels : la recommandation du tableau de bord combine les deux."),
                    ))
                };
                let pts: Vec<(f64, f64, f64)> = with.iter().filter_map(|b| Some((b.cm, b.ballistic?, b.settle?))).collect();
                let model = m.clone();
                t = t
                    .child(
                        canvas(|b, _, _| b, move |_, b, window, cx| paint_time_chart(b, &pts, &model, window, cx))
                            .w_full()
                            .h(px(200.)),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .text_sm()
                            .child(colored(tr("Premier mouvement"), pal().ballistic))
                            .child(colored(tr("Corrections"), pal().warn))
                            .child(colored("Total", pal().text))
                            .child(colored(tr("(ms par cible, selon la sensibilité)"), pal().muted)),
                    );
            }
            None => {
                t = t.child(muted(trf("Le modèle des trajectoires s'active après 5 blocs enregistrés avec trajectoires, à des sensibilités assez différentes ({0} pour l'instant). Tant qu'il est inactif, la recherche se guide sur le score seul.", &[(core.store.blocks.iter().filter(|b| b.ballistic.is_some()).count()).to_string()])));
            }
        }

        let groups: [(&str, Vec<&Block>); 3] = [
            (tr("Plus rapide"), with.iter().copied().filter(|b| b.cm < rec.cm / 1.15).collect()),
            (
                tr("Près de la recommandation"),
                with.iter().copied().filter(|b| (b.cm / rec.cm).ln().abs() <= 1.15f64.ln()).collect(),
            ),
            (tr("Plus lent"), with.iter().copied().filter(|b| b.cm > rec.cm * 1.15).collect()),
        ];
        let avg = |g: &[&Block], f: fn(&Block) -> Option<f64>| {
            let v: Vec<f64> = g.iter().filter_map(|b| f(b)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let metrics: [(&str, fn(&Block) -> Option<f64>, fn(f64) -> String); 6] = [
            (tr("Rectitude du trajet"), |b| b.eff, |v| format!("{:.0} %", v * 100.0)),
            (tr("Corrections par cible"), |b| b.corr, |v| format!("{v:.2}")),
            (tr("Écart du premier mouvement"), |b| b.bias, |v| format!("{:+.0} %", v * 100.0)),
            (tr("Stabilisation avant le clic"), |b| b.settle, |v| format!("{:.0} ms", v * 1000.0)),
            (tr("Temps de réaction"), |b| b.react, |v| format!("{:.0} ms", v * 1000.0)),
            (tr("Erreur moyenne en suivi"), |b| b.track_err, |v| format!("{v:.2}°")),
        ];
        let mut head = vec![(String::new(), 230., false)];
        head.extend(groups.iter().map(|(name, g)| (format!("{name} ({})", g.len()), 220., false)));
        t = t.child(row(head).text_sm().text_color(c(pal().muted)).mt_2());
        for (label, get, show) in metrics {
            let mut cells = vec![(label.to_string(), 230., false)];
            for (i, (_, g)) in groups.iter().enumerate() {
                cells.push((avg(g, get).map_or("-".to_string(), show), 220., i == 1));
            }
            t = t.child(row(cells));
        }
        t = t.child(h_flex().gap_3().mt_2().children(groups.iter().map(|(name, g)| {
            // les deux blocs les plus récents du groupe
            let paths: Vec<Vec<[f32; 2]>> = g.iter().rev().take(2).flat_map(|b| b.paths.iter().cloned()).collect();
            v_flex()
                .flex_1()
                .gap_1()
                .child(muted(name.to_string()))
                .child(canvas(|b, _, _| b, move |_, b, window, cx| paint_paths(b, &paths, window, cx)).w_full().h(px(130.)))
        })));
        t.child(muted(
            tr("Chaque trait est un flick, ramené à la même échelle : départ à gauche, cible dans le cercle. Un trait qui dépasse le cercle puis revient est un dépassement ; un trait qui s'arrête avant puis repart est un mouvement trop court."),
        ))
        .into_any_element()
    }
}
