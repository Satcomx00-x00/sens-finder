//! Briques d'affichage communes à toutes les pages.

use super::theme::*;
use super::SensView;
use crate::i18n::tr;
use gpui_kit::component::button::Button;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::*;

pub(crate) fn card() -> Div {
    v_flex().w_full().p_5().gap_2().rounded(px(12.)).border_1().border_color(c(pal().border)).bg(c(pal().card))
}

pub(crate) fn caption(text: &str) -> Div {
    div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(text.to_uppercase())
}

pub(crate) fn muted(text: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(c(MUTED)).child(text.into())
}

pub(crate) fn strong(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

pub(crate) fn colored(text: impl Into<SharedString>, color: u32) -> Div {
    div().text_color(c(color)).child(text.into())
}

/// Étiquette colorée arrondie (état, compteur).
pub(crate) fn pill(text: impl Into<SharedString>, color: u32) -> Div {
    div().px_2().py_0p5().rounded(px(12.)).text_xs().text_color(c(color)).bg(c(color).opacity(0.16)).child(text.into())
}

/// Ligne de tableau à colonnes de largeur fixe : (texte, largeur, gras).
pub(crate) fn row(cells: Vec<(String, f32, bool)>) -> Div {
    h_flex().gap_3().children(cells.into_iter().map(|(text, w, bold)| {
        let cell = div().w(px(w)).child(text);
        if bold {
            cell.font_weight(FontWeight::SEMIBOLD)
        } else {
            cell
        }
    }))
}

pub(crate) fn pct(v: Option<f64>) -> String {
    v.map_or("-".to_string(), |x| format!("{:.0} %", x * 100.0))
}

/// Tuile d'indicateur : icône, grande valeur, légende.
pub(crate) fn stat(icon: gpui_kit::assets::IconName, value: String, label: &str) -> Div {
    card()
        .flex_1()
        .min_w(px(170.))
        .gap_1()
        .child(Icon::new(icon).size(px(18.)).text_color(c(pal().accent)))
        .child(div().text_size(px(28.)).line_height(px(34.)).font_weight(FontWeight::BOLD).child(value))
        .child(muted(label.to_string()))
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
    Button::new(id).label(label).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
        f(this);
        cx.notify();
    }))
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
    use gpui_kit::component::WindowExt;
    let view = cx.entity().downgrade();
    Button::new(id).label(label).on_click(move |_, window, cx| {
        let (view, f, title, description) = (view.clone(), f.clone(), title.clone(), description.clone());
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
    })
}
