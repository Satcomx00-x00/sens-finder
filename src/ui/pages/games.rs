//! Jeux détectés : liste à gauche, réglages du jeu choisi à droite.

use crate::games::GameReport;
use crate::i18n::{tr, tr_dyn, trf};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{h_flex, v_flex, Sizable};
use gpui_kit::*;

impl SensView {
    fn game_detail(&self, g: &GameReport, cx: &mut Context<Self>) -> AnyElement {
        let core = &self.core;
        let s = &core.store.settings;
        let mut head = h_flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(g.name.clone()));
        if g.name == s.target_game {
            head = head.child(pill(tr("jeu cible"), pal().accent));
        }
        head = head.child(if g.installed {
            pill(tr("installé"), GOOD)
        } else {
            pill(tr("réglages seuls, jeu absent de ce PC"), MUTED)
        });
        if !g.verified {
            head = head.child(pill(tr("format non contrôlé, à vérifier en jeu"), WARN));
        }
        let mut t = card().flex_1().min_w(px(0.)).child(head);

        let mut buttons = h_flex().flex_wrap().gap_2();
        if g.name != s.target_game {
            let name = g.name.clone();
            buttons = buttons.child(Button::new("use-game").label(tr("Choisir comme jeu cible")).small().primary().on_click(
                cx.listener(move |this, _, window, cx| {
                    this.core.set_target(&name);
                    this.refresh_choices(window, cx);
                    cx.notify();
                }),
            ));
        }
        if let Some(h) = g.hfov {
            buttons = buttons.child(
                act("use-fov", trf("Utiliser ce champ de vision dans le test ({0}°)", &[format!("{h:.0}")]), cx, move |v| {
                    v.core.store.settings.fov = h.clamp(60.0, 130.0).round();
                    v.core.changed();
                })
                .small()
                .outline(),
            );
        }
        t = t.child(buttons);

        match core.game_cm(g) {
            Some(cm) => {
                t = t.child(trf("Soit {0} cm pour 360° à {1} DPI.", &[format!("{cm:.1}"), format!("{:.0}", s.dpi)]));
                if let (Some(rec), Some(v)) = (&core.rec, g.hip_value) {
                    t = t.child(strong(trf(
                        "Réglage recommandé : {0} (entre {1} et {2})",
                        &[
                            format!("{:.3}", v * cm / rec.cm),
                            format!("{:.3}", v * cm / rec.hi),
                            format!("{:.3}", v * cm / rec.lo),
                        ],
                    )));
                    if let Some(a) = g.ads_value {
                        t = t.child(trf(
                            "Visée dans la mire, en gardant le même rapport qu'aujourd'hui : {0}",
                            &[format!("{:.3}", a * cm / rec.cm)],
                        ));
                    }
                }
            }
            None if g.hip_value.is_some() => {
                t = t.child(muted(tr("Distance pour 360° pas encore mesurée : choisissez ce jeu comme cible, puis « Mesurer un tour » dans le tableau de bord.")));
            }
            None if !g.sections.is_empty() => {
                t = t.child(muted(tr("Conversion en cm pour 360° indisponible pour ce jeu.")));
            }
            None => {}
        }
        for sec in &g.sections {
            t = t.child(colored(tr_dyn(sec.title), pal().accent).font_weight(FontWeight::SEMIBOLD).mt_2());
            for (k, v) in &sec.items {
                t = t.child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .py_0p5()
                        .border_b_1()
                        .border_color(c(pal().border))
                        .child(div().flex_1().min_w(px(0.)).child(k.clone()))
                        .child(strong(v.clone())),
                );
            }
        }
        for n in &g.notes {
            t = t.child(muted(n.clone()).mt_1());
        }
        for f in &g.files {
            t = t.child(muted(trf("Source : {0}", std::slice::from_ref(f))));
        }
        t.into_any_element()
    }

    pub(crate) fn games_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(
            h_flex()
                .gap_2()
                .child(
                    Button::new("rescan")
                        .icon(IconName::RefreshCw)
                        .label(tr("Rescanner ce PC"))
                        .outline()
                        .tooltip("F5")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.core.rescan();
                            this.refresh_choices(window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    act("export", tr("Exporter le rapport (.txt)"), cx, |v| v.core.export_report())
                        .icon(IconName::Download)
                        .outline(),
                )
                .into_any_element(),
        );
        out.push(
            muted(trf(
                "Réglages lus dans les fichiers des jeux, sans les modifier. Bibliothèques Steam : {0}",
                &[if core.scan.libraries.is_empty() {
                    tr("aucune trouvée").to_string()
                } else {
                    core.scan.libraries.join(", ")
                }],
            ))
            .into_any_element(),
        );
        if core.scan.games.is_empty() {
            out.push(card().child(tr("Aucun jeu de tir pris en charge n'a été trouvé sur ce PC.")).into_any_element());
        } else {
            let shown = self.game_index.min(core.scan.games.len() - 1);
            let list = card().w(px(250.)).p_2().gap_1().children(core.scan.games.iter().enumerate().map(|(i, g)| {
                let dot = if g.installed { GOOD } else { MUTED };
                v_flex()
                    .id(("game", i))
                    .w_full()
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(c(if i == shown { pal().raised } else { pal().card }))
                    .hover(|s| s.bg(c(pal().raised)))
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(div().size(px(7.)).rounded(px(4.)).bg(c(dot)))
                            .child(g.name.clone()),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.game_index = i;
                        cx.notify();
                    }))
            }));
            out.push(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap_3()
                    .child(list)
                    .child(self.game_detail(&core.scan.games[shown], cx))
                    .into_any_element(),
            );
        }
        if !core.scan.others.is_empty() {
            out.push(
                card()
                    .child(caption(&trf("Autres jeux Steam installés, sans import ({0})", &[core.scan.others.len().to_string()])))
                    .child(core.scan.others.join(", "))
                    .child(muted(tr("Si l'un d'eux est un jeu de tir, son import peut être ajouté.")))
                    .into_any_element(),
            );
        }
        out
    }
}
