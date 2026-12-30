//! Préparation d'une session : durées prédéfinies, réglages fins et aperçu du viseur.

use crate::i18n::{tr, tr_dyn, trf};
use crate::state::PRESETS;
use crate::ui::charts::paint_crosshair;
use crate::ui::widgets::*;
use crate::ui::{Page, SensView};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{h_flex, v_flex, Disableable, Sizable};
use gpui_kit::*;

fn slider_row(label: &str, value: String, state: &Entity<SliderState>) -> Div {
    v_flex()
        .w_full()
        .gap_1()
        .py_1()
        .child(h_flex().justify_between().child(label.to_string()).child(strong(value)))
        .child(Slider::new(state))
}

impl SensView {
    pub(crate) fn test_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = &self.core.store.settings;
        let running = self.core.session.is_some();

        let presets = h_flex().w_full().items_center().gap_1().children(PRESETS.iter().enumerate().map(
            |(i, &(name, blocks, flick, track))| {
                let selected = s.n_blocks == blocks && s.flick_dur == flick && s.track_dur == track;
                let button = Button::new(("preset", i))
                    .label(tr_dyn(name))
                    .small()
                    .tooltip(trf(
                        "{0} blocs · flicks {1} s · suivi {2} s",
                        &[blocks.to_string(), format!("{flick:.0}"), format!("{track:.0}")],
                    ))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        let s = &mut this.core.store.settings;
                        (s.n_blocks, s.flick_dur, s.track_dur) = (blocks, flick, track);
                        this.core.changed();
                        this.sync_sliders(window, cx);
                        cx.notify();
                    }));
                if selected {
                    button.primary()
                } else {
                    button.outline()
                }
            },
        ));

        let tuning = card()
            .flex_1()
            .child(caption(tr("Réglages de la session")))
            .child(slider_row(tr("Blocs"), s.n_blocks.to_string(), &self.sliders.blocks))
            .child(slider_row(tr("Durée des flicks"), format!("{:.0} s", s.flick_dur), &self.sliders.flick))
            .child(slider_row(tr("Durée du suivi"), format!("{:.0} s", s.track_dur), &self.sliders.track))
            .child(slider_row(
                tr("Style de jeu"),
                trf(
                    "{0} % flicks, {1} % suivi",
                    &[format!("{:.0}", s.w_flick * 100.0), format!("{:.0}", (1.0 - s.w_flick) * 100.0)],
                ),
                &self.sliders.style,
            ))
            .child(setting(
                tr("Champ de vision"),
                "",
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        act("fov-", "-", cx, |v| {
                            v.core.store.settings.fov = (v.core.store.settings.fov - 1.0).max(60.0);
                            v.core.changed();
                        })
                        .small()
                        .outline(),
                    )
                    .child(div().w(px(52.)).text_center().child(format!("{:.0}°", s.fov)))
                    .child(
                        act("fov+", "+", cx, |v| {
                            v.core.store.settings.fov = (v.core.store.settings.fov + 1.0).min(130.0);
                            v.core.changed();
                        })
                        .small()
                        .outline(),
                    ),
            ));

        let x = s.crosshair;
        let summary = card()
            .w(px(330.))
            .flex_shrink_0()
            .child(caption(tr("Viseur")))
            .child(canvas(|b, _, _| b, move |_, b, window, _| paint_crosshair(b, &x, window)).w_full().h(px(130.)))
            .child(
                h_flex().child(
                    Button::new("edit-crosshair")
                        .label(tr("Modifier le viseur"))
                        .small()
                        .outline()
                        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Crosshair, cx))),
                ),
            )
            .child(muted(trf(
                "{0} blocs au plus, environ {1} min. Arrêt automatique dès que le résultat est stable. Échap met en pause.",
                &[s.n_blocks.to_string(), format!("{:.0}", s.session_minutes())],
            )))
            .child(
                Button::new("start")
                    .icon(IconName::Play)
                    .label(if running { tr("Session en cours...") } else { tr("Démarrer une session") })
                    .primary()
                    .small()
                    .w_full()
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.start_session();
                        cx.notify();
                    })),
            );

        vec![presets.into_any_element(), h_flex().w_full().items_start().gap_3().child(tuning).child(summary).into_any_element()]
    }
}
