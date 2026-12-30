//! Éditeur de viseur et code de partage.

use crate::crosshair::{Crosshair, COLORS, STYLES};
use crate::i18n::{tr, tr_dyn};
use crate::ui::charts::paint_crosshair_on;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Sizable, WindowExt};
use gpui_kit::*;

/// Fonds d'essai : les teintes qu'on a le plus souvent derrière le viseur.
const BACKGROUNDS: [(&str, u32); 4] = [("Nuit", 0x0E121A), ("Ciel", 0x8DB8E8), ("Sable", 0xC9AE7C), ("Végétation", 0x4C6B3C)];

/// Viseurs tout prêts, au format du code de partage.
const MODELS: [&str; 6] = [
    "SF1-0-78FFAA-6-2-3-2-1",
    "SF1-1-00E5FF-6-2-3-3-1",
    "SF1-3-FFFFFF-5-2-4-1-1",
    "SF1-2-FFEB3B-7-2-3-2-1",
    "SF1-0-FF4D6D-10-1-0-2-0",
    "SF1-0-FFFFFF-4-3-2-2-1",
];

impl SensView {
    fn edit_crosshair(&mut self, edit: impl FnOnce(&mut Crosshair)) {
        let x = &mut self.core.store.settings.crosshair;
        edit(x);
        *x = x.clamped();
        self.core.save();
    }

    fn crosshair_stepper(
        id: &'static str,
        label: &str,
        value: u8,
        cx: &mut Context<Self>,
        field: fn(&mut Crosshair) -> &mut u8,
    ) -> Div {
        setting(
            label,
            "",
            h_flex()
                .items_center()
                .gap_2()
                .child(
                    act((id, 0usize), "-", cx, move |v| v.edit_crosshair(|x| *field(x) = field(x).saturating_sub(1)))
                        .small()
                        .outline(),
                )
                .child(div().w(px(40.)).text_center().child(value.to_string()))
                .child(
                    act((id, 1usize), "+", cx, move |v| v.edit_crosshair(|x| *field(x) = field(x).saturating_add(1)))
                        .small()
                        .outline(),
                ),
        )
    }

    pub(crate) fn crosshair_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let x = self.core.store.settings.crosshair;
        let background = BACKGROUNDS[self.preview_bg].1;
        let swatches = h_flex().gap_2().items_center().children(BACKGROUNDS.iter().enumerate().map(|(i, &(name, color))| {
            let selected = i == self.preview_bg;
            h_flex()
                .id(("bg", i))
                .items_center()
                .gap_1p5()
                .px_2()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(c(if selected { pal().accent } else { pal().border }))
                .cursor_pointer()
                .hover(|s| s.bg(c(pal().hover)))
                .child(div().size(px(10.)).rounded(px(5.)).bg(c(color)))
                .child(muted(tr_dyn(name)))
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                    v.preview_bg = i;
                    cx.notify();
                }))
        }));
        let view = |zoom: f32| {
            canvas(|b, _, _| b, move |_, b, window, _| paint_crosshair_on(b, &x, background, zoom, window)).w_full().h(px(220.))
        };
        let preview = card()
            .child(caption(tr("Aperçu")))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(v_flex().flex_1().gap_1().child(view(1.0)).child(muted(tr("Taille réelle"))))
                    .child(v_flex().flex_1().gap_1().child(view(5.0)).child(muted("× 5"))),
            )
            .child(swatches);

        let models = card().child(caption(tr("Modèles"))).child(h_flex().flex_wrap().gap_2().children(
            MODELS.iter().enumerate().map(|(i, code)| {
                let model = Crosshair::parse(code).unwrap_or_default();
                div()
                    .id(("model", i))
                    .p(px(2.))
                    .rounded(px(6.))
                    .border_2()
                    .border_color(c(if model == x { pal().accent } else { pal().border }))
                    .cursor_pointer()
                    .hover(|s| s.border_color(c(pal().accent)))
                    .child(
                        canvas(|b, _, _| b, move |_, b, window, _| paint_crosshair_on(b, &model, background, 1.6, window))
                            .size(px(72.)),
                    )
                    .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                        v.edit_crosshair(|x| *x = model);
                        cx.notify();
                    }))
            }),
        ));

        let styles = h_flex().flex_wrap().gap_2().children(STYLES.iter().enumerate().map(|(i, name)| {
            let b = act(("style", i), tr_dyn(name), cx, move |v| v.edit_crosshair(|x| x.style = i as u8)).small();
            if x.style as usize == i {
                b.primary()
            } else {
                b.outline()
            }
        }));
        let colors = h_flex().flex_wrap().gap_2().children(COLORS.iter().enumerate().map(|(i, &color)| {
            div()
                .id(("color", i))
                .size(px(30.))
                .rounded(px(15.))
                .bg(c(color))
                .border_2()
                .border_color(c(if x.color == color { pal().text } else { pal().border }))
                .cursor_pointer()
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                    v.edit_crosshair(|x| x.color = color);
                    cx.notify();
                }))
        }));
        let outline = Switch::new("outline").checked(x.outline).on_click(cx.listener(|v, on: &bool, _, cx| {
            let on = *on;
            v.edit_crosshair(|x| x.outline = on);
            cx.notify();
        }));
        let shape = card().flex_1().child(caption(tr("Forme"))).child(styles).child(caption(tr("Couleur")).mt_3()).child(colors);
        let size = card()
            .flex_1()
            .child(caption(tr("Dimensions")))
            .child(Self::crosshair_stepper("len", tr("Longueur ou rayon"), x.length, cx, |x| &mut x.length))
            .child(Self::crosshair_stepper("thick", tr("Épaisseur"), x.thickness, cx, |x| &mut x.thickness))
            .child(Self::crosshair_stepper("gap", tr("Écart au centre"), x.gap, cx, |x| &mut x.gap))
            .child(Self::crosshair_stepper("dotsize", tr("Taille du point"), x.dot, cx, |x| &mut x.dot))
            .child(setting(tr("Contour noir"), "", outline));

        let code = x.code();
        let copy = code.clone();
        let share = card().child(caption(tr("Code de partage"))).child(strong(code)).child(
            h_flex()
                .gap_2()
                .child(Button::new("copy").icon(IconName::Copy).label(tr("Copier le code")).small().primary().on_click(
                    move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        window.push_notification(Notification::success(tr("Code copié.")), cx);
                    },
                ))
                .child(Button::new("paste").label(tr("Coller un code")).small().outline().on_click(cx.listener(
                    |v, _, window, cx| {
                        let note = match cx.read_from_clipboard().and_then(|i| i.text()).and_then(|t| Crosshair::parse(&t)) {
                            Some(new) => {
                                v.edit_crosshair(|x| *x = new);
                                Notification::success(tr("Viseur appliqué."))
                            }
                            None => Notification::warning(tr("Le presse-papiers ne contient pas de code de viseur.")),
                        };
                        window.push_notification(note, cx);
                        cx.notify();
                    },
                )))
                .child(
                    act("default-x", tr("Viseur par défaut"), cx, |v| v.edit_crosshair(|x| *x = Crosshair::default()))
                        .small()
                        .ghost(),
                ),
        );
        vec![
            preview.into_any_element(),
            models.into_any_element(),
            h_flex().w_full().items_start().gap_3().child(shape).child(size).into_any_element(),
            share.into_any_element(),
        ]
    }
}
