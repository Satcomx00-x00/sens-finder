//! Journal des sessions et des réglages appliqués, avec retour en arrière.

use crate::i18n::{tr, tr_dyn, trf};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::SensView;
use gpui_kit::component::{h_flex, Sizable};
use gpui_kit::*;

impl SensView {
    pub(crate) fn history_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let history = &self.core.store.history;
        if history.is_empty() {
            return vec![card()
                .child(caption(tr("Journal")))
                .child(tr("Rien pour l'instant. Chaque session terminée et chaque réglage appliqué dans un jeu apparaîtront ici, avec de quoi revenir en arrière."))
                .into_any_element()];
        }
        history
            .iter()
            .enumerate()
            .rev()
            .map(|(i, e)| {
                let color = match e.kind.as_str() {
                    "Session" => pal().accent,
                    "Restauration" => WARN,
                    _ => GOOD,
                };
                let mut t = card()
                    .child(
                        h_flex()
                            .items_center()
                            .gap_2()
                            .child(pill(tr_dyn(&e.kind), color))
                            .child(strong(e.game.clone()))
                            .child(muted(e.date.clone())),
                    )
                    .child(e.summary.clone());
                for d in &e.details {
                    t = t.child(muted(d.clone()));
                }
                if !e.backup.is_empty() {
                    t = if std::path::Path::new(&e.backup).is_file() {
                        t.child(
                            h_flex().child(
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
                                .small()
                                .outline(),
                            ),
                        )
                    } else {
                        t.child(muted(tr("Sauvegarde introuvable : restauration impossible.")))
                    };
                }
                t.into_any_element()
            })
            .collect()
    }
}
