//! Une page par fichier ; chacune ajoute ses méthodes à `SensView`.

mod analysis;
mod crosshair;
mod dashboard;
mod games;
mod history;
mod settings;
mod test;

use super::theme::*;
use super::widgets::*;
use super::{Page, SensView};
use crate::i18n::{tr, trf};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::h_flex;
use gpui_kit::*;

impl SensView {
    /// Écran des pages de résultats tant qu'il n'y a pas assez de mesures.
    pub(super) fn onboarding(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let steps = [
            ("1", tr("Lancez une session"), tr("Chaque bloc utilise une sensibilité différente, que vous ne voyez pas. Vous enchaînez des flicks (cliquer sur des cibles) puis du suivi (rester sur une cible mobile).")),
            ("2", tr("Le modèle apprend"), tr("Après chaque bloc, il analyse vos trajectoires et vos scores, met à jour sa courbe de performance et choisit la prochaine sensibilité à essayer.")),
            ("3", tr("Appliquez le résultat"), tr("La sensibilité recommandée s'affiche ici et peut être réglée directement dans votre jeu cible. Comptez deux à trois sessions pour une estimation fiable.")),
        ];
        let mut how = card().child(caption(tr("Comment ça marche")));
        for (n, title, text) in steps {
            how = how.child(
                h_flex().items_start().gap_3().mt_2().child(pill(n, pal().accent)).child(
                    div()
                        .flex_1()
                        .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(colored(text, pal().muted)),
                ),
            );
        }
        how = how.child(
            h_flex().mt_3().child(
                Button::new("to-test")
                    .label(tr("Préparer un test"))
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.go(Page::Test, cx))),
            ),
        );
        let mut out = vec![how.into_any_element()];
        let n = self.core.store.blocks.len();
        if n > 0 {
            out.push(muted(trf("{0} bloc(s) enregistré(s) : il en faut au moins 3.", &[n.to_string()])).into_any_element());
        }
        out
    }
}
