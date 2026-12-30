//! Tableau de bord : valeur recommandée sur la règle, jeu cible, résumé et progression.

use crate::games;
use crate::i18n::{tr, trf};
use crate::optimizer::Rec;
use crate::ui::charts::{paint_ruler, paint_trend};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::{Page, SensView};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::*;

/// Niveau de confiance d'une recommandation : libellé et couleur.
fn confidence(rec: &Rec) -> (&'static str, u32) {
    let ratio = rec.hi / rec.lo;
    if ratio < 1.25 && rec.n >= 20 {
        (tr("Confiance élevée"), pal().good)
    } else if ratio < 1.6 {
        (tr("Confiance moyenne"), pal().warn)
    } else {
        (tr("Confiance faible"), pal().bad)
    }
}

impl SensView {
    fn recommendation(&self, rec: &Rec) -> AnyElement {
        let s = &self.core.store.settings;
        let (conf, col) = confidence(rec);
        let data = rec.clone();
        let current = s.current_cm();
        let mut panel = card()
            .child(caption(tr("Sensibilité recommandée")))
            .child(
                h_flex()
                    .w_full()
                    .items_center()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .font_family(NUMERIC)
                            .text_size(px(34.))
                            .line_height(px(38.))
                            .text_color(c(pal().accent))
                            .child(format!("{:.1}", rec.cm)),
                    )
                    .child(v_flex().child(tr("cm pour 360°")).child(muted(trf(
                        "probablement entre {0} et {1} cm",
                        &[format!("{:.0}", rec.lo), format!("{:.0}", rec.hi)],
                    ))))
                    .child(div().flex_1())
                    .child(pill(conf, col))
                    .child(muted(trf("{0} % de chances d'être à ±10 %", &[format!("{:.0}", rec.p_near * 100.0)]))),
            )
            .child(canvas(|b, _, _| b, move |_, b, window, cx| paint_ruler(b, &data, current, window, cx)).w_full().h(px(72.)));
        if rec.n < 20 {
            panel = panel.child(muted(tr("Encore peu de mesures : refaites une ou deux sessions avant de vous y fier.")));
        }
        if rec.cm < s.min_cm * 1.15 || rec.cm > s.max_cm / 1.15 {
            panel = panel.child(colored(
                tr("L'optimum touche le bord de la plage de recherche : la prochaine session ira voir au-delà."),
                pal().warn,
            ));
        }
        panel.into_any_element()
    }

    /// Le jeu cible et la prochaine chose à faire.
    fn next_step(&self, rec: Option<&Rec>, cx: &mut Context<Self>) -> Div {
        let core = &self.core;
        let target = core.store.settings.target_game.clone();
        let Some(rec) = rec else {
            return card()
                .child(caption(tr("Prochaine étape")))
                .child(tr("Jouez une première session pour obtenir une recommandation."))
                .child(
                    h_flex().child(
                        Button::new("first")
                            .label(tr("Préparer un test"))
                            .small()
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Test, cx))),
                    ),
                );
        };
        if target.is_empty() {
            return card()
                .child(caption(tr("Prochaine étape")))
                .child(tr("Choisissez un jeu cible dans la barre du haut pour obtenir la valeur à régler."));
        }
        let mut t = card().child(caption(&trf("Dans {0}", std::slice::from_ref(&target))));
        let can_set = core.target().is_some_and(games::can_apply);
        match (core.target_value(rec.cm), core.target_value(rec.hi), core.target_value(rec.lo)) {
            (Some(v), Some(a), Some(b)) => {
                t = t
                    .child(property(tr("sensibilité à régler"), format!("{v:.3}")))
                    .child(property(tr("Fourchette"), trf("{0} à {1}", &[format!("{a:.3}"), format!("{b:.3}")])));
                if can_set {
                    let question = trf("Régler {0} sur {1}", &[target.clone(), format!("{v:.3}")]);
                    let mut buttons = h_flex().flex_wrap().gap_2().child(
                        confirm(
                            "apply",
                            question.clone(),
                            question,
                            trf("Le fichier de réglages de {0} va être modifié (visée libre et visée dans la mire, dans les mêmes proportions). Une sauvegarde est faite avant. Fermez le jeu d'abord.", std::slice::from_ref(&target)),
                            cx,
                            |this| this.core.do_apply(),
                        )
                        .primary(),
                    );
                    if core.measure.is_none() {
                        buttons = buttons.child(
                            act("remeasure", tr("Refaire la mesure du tour (F7)"), cx, |v| v.core.start_measure()).outline(),
                        );
                    }
                    t = t.child(buttons);
                }
            }
            _ if can_set && core.measure.is_none() => {
                t = t
                    .child(trf(
                        "Pour régler {0} il manque une seule mesure : un tour complet en jeu avec votre réglage actuel.",
                        std::slice::from_ref(&target),
                    ))
                    .child(
                        h_flex().child(
                            act("measure", trf("Mesurer un tour dans {0} (touche F7)", std::slice::from_ref(&target)), cx, |v| {
                                v.core.start_measure()
                            })
                            .primary(),
                        ),
                    );
            }
            _ if !can_set => {
                t = t.child(muted(trf(
                    "La conversion vers le réglage de {0} n'est pas disponible pour ce jeu.",
                    std::slice::from_ref(&target),
                )));
            }
            _ => {}
        }
        if let Some(m) = &core.measure {
            t = t.child(strong(trf("Mesure d'un tour complet dans {0}", std::slice::from_ref(&m.game))));
            t = if m.counting {
                t.child(colored(tr("Comptage en cours : terminez le tour, puis appuyez sur F7."), pal().accent))
            } else {
                t.child(tr("1. Passez dans le jeu et visez un repère précis."))
                    .child(tr("2. Appuyez sur F7 (un bip confirme)."))
                    .child(tr("3. Tournez vers la droite d'un tour complet, jusqu'à revenir exactement sur le repère. Vous pouvez soulever et reposer la souris."))
                    .child(tr("4. Appuyez de nouveau sur F7."))
            };
            t = t.child(h_flex().child(act("measure-stop", tr("Annuler la mesure"), cx, |v| v.core.stop_measure()).outline()));
        }
        t
    }

    pub(crate) fn dashboard_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let sessions = core.sessions();
        let mut out: Vec<AnyElement> = Vec::new();
        if let Some(rec) = &core.rec {
            out.push(self.recommendation(rec));
        }

        let best = sessions.iter().filter_map(|s| s.throughput).fold(None, |a: Option<f64>, v| Some(a.map_or(v, |a| a.max(v))));
        let summary = card()
            .child(caption(tr("Résumé")))
            .child(property(tr("sessions jouées"), sessions.len().to_string()))
            .child(property(tr("blocs au total"), core.store.blocks.len().to_string()))
            .child(property(tr("meilleur débit (bits/s)"), best.map_or("-".into(), |v| format!("{v:.2}"))))
            .child(property(
                tr("d'après les trajectoires"),
                core.time_model.as_ref().map_or("-".into(), |m| format!("{:.1} cm", m.cm_star)),
            ));
        out.push(
            h_flex()
                .w_full()
                .items_start()
                .gap_3()
                .child(div().flex_1().min_w(px(0.)).child(self.next_step(core.rec.as_ref(), cx)))
                .child(div().w(px(330.)).flex_shrink_0().child(summary))
                .into_any_element(),
        );

        if sessions.len() >= 2 {
            let flicks: Vec<f64> = sessions.iter().filter_map(|s| s.throughput).collect();
            let tracking: Vec<f64> = sessions.iter().filter_map(|s| s.tracking).map(|v| v * 100.0).collect();
            let chart = |title: &str, values: Vec<f64>, unit: &'static str| {
                card().flex_1().min_w(px(340.)).child(caption(title)).child(
                    canvas(|b, _, _| b, move |_, b, window, cx| paint_trend(b, &values, unit, window, cx)).w_full().h(px(130.)),
                )
            };
            out.push(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_3()
                    .child(chart(tr("Progression des flicks (bits/s)"), flicks, ""))
                    .child(chart(tr("Progression du suivi (% sur la cible)"), tracking, "%"))
                    .into_any_element(),
            );
        }
        if core.rec.is_none() {
            out.extend(self.onboarding(cx));
        }
        out
    }
}
