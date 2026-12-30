//! Éditeur de viseur et code de partage.

use crate::crosshair::{Crosshair, COLORS, STYLES};
use crate::i18n::{tr, tr_dyn};
use crate::ui::charts::paint_crosshair;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, Sizable, WindowExt};
use gpui_kit::*;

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
        let preview = card()
            .child(caption(tr("Aperçu")))
            .child(canvas(|b, _, _| b, move |_, b, window, _| paint_crosshair(b, &x, window)).w_full().h(px(220.)));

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
            h_flex().w_full().items_start().gap_3().child(shape).child(size).into_any_element(),
            share.into_any_element(),
        ]
    }
}
