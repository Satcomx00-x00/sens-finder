//! Briques d'affichage : panneaux groupés, lignes de propriétés, tableaux.

use super::theme::*;
use super::SensView;
use crate::i18n::{tr, trf};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{h_flex, v_flex, Sizable, WindowExt};
use gpui_kit::*;

/// Panneau bordé.
pub(crate) fn card() -> Div {
    v_flex().w_full().p_3().gap_2().rounded(px(6.)).border_1().border_color(c(pal().border)).bg(c(pal().surface))
}

/// Titre d'un panneau, souligné sur toute sa largeur.
pub(crate) fn caption(text: &str) -> Div {
    div().w_full().pb_1p5().border_b_1().border_color(c(pal().border)).font_weight(FontWeight::SEMIBOLD).child(text.to_string())
}

pub(crate) fn muted(text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(c(pal().muted)).child(text.into())
}

pub(crate) fn strong(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

pub(crate) fn colored(text: impl Into<SharedString>, color: u32) -> Div {
    div().text_color(c(color)).child(text.into())
}

/// Étiquette d'état.
pub(crate) fn pill(text: impl Into<SharedString>, color: u32) -> Div {
    div()
        .px_1p5()
        .rounded(px(3.))
        .border_1()
        .border_color(c(color).opacity(0.5))
        .text_xs()
        .text_color(c(color))
        .child(text.into())
}

/// Ligne de tableau à colonnes de largeur fixe : (texte, largeur, gras).
pub(crate) fn row(cells: Vec<(String, f32, bool)>) -> Div {
    h_flex().w_full().gap_3().py_0p5().border_b_1().border_color(c(pal().border).opacity(0.5)).children(cells.into_iter().map(
        |(text, w, bold)| {
            let cell = div().w(px(w)).child(text);
            if bold {
                cell.font_weight(FontWeight::SEMIBOLD)
            } else {
                cell
            }
        },
    ))
}

/// Met `text` dans le presse-papiers et le confirme.
pub(crate) fn copy(text: String, window: &mut Window, cx: &mut App) {
    let note = trf("Copié : {0}", std::slice::from_ref(&text));
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    window.push_notification(Notification::success(note), cx);
}

/// Petit bouton qui copie une valeur.
pub(crate) fn copy_button(id: impl Into<ElementId>, text: String) -> Button {
    Button::new(id).icon(IconName::Copy).xsmall().ghost().on_click(move |_, window, cx| copy(text.clone(), window, cx))
}

pub(crate) fn pct(v: Option<f64>) -> String {
    v.map_or("-".to_string(), |x| format!("{:.0} %", x * 100.0))
}

/// Ligne « nom : valeur » d'une grille de propriétés.
pub(crate) fn property(label: &str, value: String) -> Div {
    h_flex()
        .w_full()
        .gap_3()
        .py_1()
        .border_b_1()
        .border_color(c(pal().border).opacity(0.5))
        .child(div().flex_1().min_w(px(0.)).text_color(c(pal().muted)).child(label.to_string()))
        .child(div().font_family(NUMERIC).child(value))
}

/// Ligne de réglage : libellé et explication à gauche, commande à droite.
pub(crate) fn setting(label: &str, hint: impl Into<SharedString>, control: impl IntoElement) -> Div {
    let hint: SharedString = hint.into();
    let mut left = v_flex().flex_1().min_w(px(0.)).child(div().child(label.to_string()));
    if !hint.is_empty() {
        left = left.child(muted(hint));
    }
    h_flex().w_full().items_center().gap_4().py_1().child(left).child(div().flex_shrink_0().child(control))
}

/// Bouton dont le clic modifie la vue puis la redessine.
pub(crate) fn act(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &mut Context<SensView>,
    f: impl Fn(&mut SensView) + 'static,
) -> Button {
    Button::new(id).label(label).small().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
        f(this);
        cx.notify();
    }))
}

/// Ouvre une demande de confirmation avant d'exécuter `f`.
pub(crate) fn ask(
    view: WeakEntity<SensView>,
    title: String,
    description: String,
    window: &mut Window,
    cx: &mut App,
    f: impl Fn(&mut SensView) + Clone + 'static,
) {
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let (view, f) = (view.clone(), f.clone());
        dialog
            .confirm()
            .button_props(DialogButtonProps::default().ok_text(tr("Confirmer")).cancel_text(tr("Annuler")))
            .title(title.clone())
            .description(description.clone())
            .on_ok(move |_, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    f(this);
                    cx.notify();
                });
                true
            })
    });
}

/// Bouton qui demande confirmation avant d'agir.
pub(crate) fn confirm(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    title: String,
    description: String,
    cx: &mut Context<SensView>,
    f: impl Fn(&mut SensView) + Clone + 'static,
) -> Button {
    let view = cx.entity().downgrade();
    Button::new(id).label(label).small().on_click(move |_, window, cx| {
        ask(view.clone(), title.clone(), description.clone(), window, cx, f.clone());
    })
}
