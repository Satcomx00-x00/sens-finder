//! Journal des sessions et des réglages appliqués, en tableau, avec retour en arrière.

use crate::i18n::{tr, tr_dyn, trf};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

/// Largeurs des colonnes : date, type, jeu, action.
const DATE: f32 = 130.;
const KIND: f32 = 140.;
const GAME: f32 = 130.;
const ACTION: f32 = 170.;

fn line() -> Div {
    h_flex().w_full().items_start().gap_3().px_3().py_2().border_b_1().border_color(c(pal().border))
}

impl SensView {
    pub(crate) fn history_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let history = &self.core.store.history;
        if history.is_empty() {
            return vec![card()
                .child(caption(tr("Journal")))
                .child(tr("Rien pour l'instant. Chaque session terminée et chaque réglage appliqué dans un jeu apparaîtront ici, avec de quoi revenir en arrière."))
                .into_any_element()];
        }
        let head = line()
            .bg(c(pal().sunken))
            .font_weight(FontWeight::SEMIBOLD)
            .child(div().w(px(DATE)).child(tr("Date")))
            .child(div().w(px(KIND)).child(tr("Type")))
            .child(div().w(px(GAME)).child(tr("Jeu")))
            .child(div().flex_1().child(tr("Détail")))
            .child(div().w(px(ACTION)));
        let rows = history.iter().enumerate().rev().map(|(i, e)| {
            let color = match e.kind.as_str() {
                "Session" => pal().accent,
                "Restauration" => pal().warn,
                _ => pal().good,
            };
            let mut detail = v_flex().flex_1().min_w(px(0.)).child(e.summary.clone());
            for d in &e.details {
                detail = detail.child(muted(d.clone()));
            }
            let mut action = h_flex().w(px(ACTION)).justify_end();
            if !e.backup.is_empty() {
                action = if std::path::Path::new(&e.backup).is_file() {
                    action.child(
                        confirm(
                            ("restore", i),
                            tr("Restaurer l'état d'avant"),
                            tr("Restaurer l'état d'avant").to_string(),
                            trf(
                                "Le fichier {0} sera remis dans son état d'avant. L'état actuel est sauvegardé.",
                                std::slice::from_ref(&e.file),
                            ),
                            cx,
                            move |v| v.core.do_restore(i),
                        )
                        .outline(),
                    )
                } else {
                    action.child(muted(tr("Sauvegarde introuvable : restauration impossible.")))
                };
            }
            line()
                .child(div().w(px(DATE)).font_family(NUMERIC).child(e.date.clone()))
                .child(div().w(px(KIND)).child(h_flex().child(pill(tr_dyn(&e.kind), color))))
                .child(div().w(px(GAME)).child(e.game.clone()))
                .child(detail)
                .child(action)
        });
        vec![card().p_0().gap_0().overflow_hidden().child(head).children(rows).into_any_element()]
    }
}
