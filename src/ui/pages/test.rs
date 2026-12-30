//! Préparation d'une session : durées prédéfinies, réglages fins et aperçu du viseur.

use crate::i18n::{tr, tr_dyn, trf};
use crate::state::PRESETS;
use crate::ui::charts::paint_crosshair;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::{Page, SensView};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{h_flex, v_flex, Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder;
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

        let presets = h_flex().w_full().gap_3().children(PRESETS.iter().enumerate().map(|(i, &(name, blocks, flick, track))| {
            let selected = s.n_blocks == blocks && s.flick_dur == flick && s.track_dur == track;
            let mut preview = s.clone();
            (preview.n_blocks, preview.flick_dur, preview.track_dur) = (blocks, flick, track);
            card()
                .id(("preset", i))
                .flex_1()
                .gap_0p5()
                .cursor_pointer()
                .when(selected, |d| d.border_color(c(pal().accent)).bg(c(pal().accent).opacity(0.10)))
                .hover(|d| d.border_color(c(pal().accent)))
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(tr_dyn(name)))
                        .child(
                            div()
                                .font_family(NUMERIC)
                                .text_size(px(18.))
                                .text_color(c(if selected { pal().accent } else { pal().muted }))
                                .child(format!("~{:.0} min", preview.session_minutes())),
                        ),
                )
                .child(muted(trf(
                    "{0} blocs · flicks {1} s · suivi {2} s",
                    &[blocks.to_string(), format!("{flick:.0}"), format!("{track:.0}")],
                )))
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    let s = &mut this.core.store.settings;
                    (s.n_blocks, s.flick_dur, s.track_dur) = (blocks, flick, track);
                    this.core.changed();
                    this.sync_sliders(window, cx);
                    cx.notify();
                }))
        }));

        // le déroulé : un segment par bloc, partagé entre flicks et suivi selon les durées
        let flick_part = if s.w_flick > 0.01 { s.flick_dur as f32 } else { 0.0 };
        let track_part = if s.w_flick < 0.99 { s.track_dur as f32 } else { 0.0 };
        let timeline = card()
            .child(
                h_flex()
                    .items_end()
                    .gap_3()
                    .child(
                        div()
                            .font_family(NUMERIC)
                            .text_size(px(30.))
                            .line_height(px(32.))
                            .child(format!("~{:.0}", s.session_minutes())),
                    )
                    .child(div().pb_0p5().child("min"))
                    .child(div().flex_1())
                    .child(h_flex().items_center().gap_1p5().child(div().size(px(8.)).bg(c(pal().accent))).child(muted("Flicks")))
                    .child(
                        h_flex().items_center().gap_1p5().child(div().size(px(8.)).bg(c(pal().point))).child(muted(tr("Suivi"))),
                    ),
            )
            .child(h_flex().w_full().h(px(22.)).gap(px(3.)).children((0..s.n_blocks).map(|_| {
                let part = |grow: f32, color: u32| {
                    let mut d = div().h_full().bg(c(color));
                    d.style().flex_grow = Some(grow);
                    d.style().flex_basis = Some(px(0.).into());
                    d
                };
                h_flex()
                    .flex_1()
                    .h_full()
                    .rounded(px(3.))
                    .overflow_hidden()
                    .children((flick_part > 0.0).then(|| part(flick_part, pal().accent)))
                    .children((track_part > 0.0).then(|| part(track_part, pal().point)))
            })))
            .child(muted(trf(
                "{0} blocs au plus, environ {1} min. Arrêt automatique dès que le résultat est stable. Échap met en pause.",
                &[s.n_blocks.to_string(), format!("{:.0}", s.session_minutes())],
            )));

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
            .child(
                Button::new("start")
                    .icon(IconName::Play)
                    .label(if running { tr("Session en cours...") } else { tr("Démarrer une session") })
                    .primary()
                    .w_full()
                    .disabled(running)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.start_session();
                        cx.notify();
                    })),
            );

        vec![
            presets.into_any_element(),
            timeline.into_any_element(),
            h_flex().w_full().items_start().gap_3().child(tuning).child(summary).into_any_element(),
        ]
    }
}
