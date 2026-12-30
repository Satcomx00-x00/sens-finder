//! Réglages de l'application : apparence, souris, recherche, données, raccourcis, à propos.

use crate::i18n::{tr, tr_dyn, trf};
use crate::state::Settings;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use crate::ui::{SensView, PAGES};
use crate::update::{self, Status as UpdateStatus};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, Sizable};
use gpui_kit::*;

impl SensView {
    /// Réglage numérique à boutons moins / plus.
    fn number(id: &'static str, value: String, cx: &mut Context<Self>, dec: fn(&mut Settings), inc: fn(&mut Settings)) -> Div {
        h_flex()
            .items_center()
            .gap_2()
            .child(
                act((id, 0usize), "-", cx, move |v| {
                    dec(&mut v.core.store.settings);
                    v.core.changed();
                })
                .small()
                .outline(),
            )
            .child(div().w(px(80.)).text_center().font_weight(FontWeight::SEMIBOLD).child(value))
            .child(
                act((id, 1usize), "+", cx, move |v| {
                    inc(&mut v.core.store.settings);
                    v.core.changed();
                })
                .small()
                .outline(),
            )
    }

    pub(crate) fn settings_page(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let s = &core.store.settings;

        let themes = h_flex().gap_1().children(THEMES.iter().enumerate().map(|(i, name)| {
            let b = Button::new(("theme", i))
                .label(tr_dyn(name))
                .small()
                .on_click(cx.listener(move |v, _: &ClickEvent, window, cx| v.set_theme(i, window, cx)));
            if (s.theme as usize).min(THEMES.len() - 1) == i {
                b.primary()
            } else {
                b.outline()
            }
        }));
        let appearance = card()
            .child(caption(tr("Apparence")))
            .child(setting(tr("Langue"), "", div().w(px(200.)).child(Select::new(&self.language_select).small())))
            .child(setting(tr("Thème"), "", themes))
            .child(setting(
                tr("Menu réduit"),
                "Ctrl+B",
                Switch::new("collapsed").checked(s.sidebar_collapsed).on_click(cx.listener(|v, on: &bool, _, cx| {
                    v.core.store.settings.sidebar_collapsed = *on;
                    v.core.save();
                    cx.notify();
                })),
            ));

        let mouse_name = core.mouse.name.clone().unwrap_or_else(|| tr("Souris non identifiée").into());
        let mut mouse = card()
            .child(caption(tr("Souris")))
            .child(setting(
                &mouse_name,
                core.mouse.dpi_note.clone(),
                Self::number(
                    "dpi",
                    format!("{:.0} DPI", s.dpi),
                    cx,
                    |s| s.dpi = (s.dpi - 50.0).max(100.0),
                    |s| s.dpi = (s.dpi + 50.0).min(32000.0),
                ),
            ))
            .child(setting(
                tr("Vérifier le DPI à la règle"),
                core.calib_result.map(|m| trf("DPI mesuré : {0}", &[format!("{m:.0}")])).unwrap_or_default(),
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(Self::number(
                        "calib",
                        format!("{:.0} cm", s.calib_cm),
                        cx,
                        |s| s.calib_cm = (s.calib_cm - 1.0).max(3.0),
                        |s| s.calib_cm = (s.calib_cm + 1.0).min(40.0),
                    ))
                    .child(act("calib-go", tr("Mesurer le DPI"), cx, |v| v.core.start_calib()).small().outline()),
            ))
            .child(h_flex().child(act("redetect", tr("Tout redétecter"), cx, |v| v.core.auto_fill()).small().outline()));
        if core.calib_result.is_some_and(|m| (m / s.dpi).ln().abs() > 0.08) {
            mouse =
                mouse.child(colored(tr("Écart notable avec le DPI affiché : corrigez-le ou refaites la mesure."), pal().warn));
        }
        if let (Some(speed), Some(accel)) = (core.mouse.win_speed, core.mouse.win_accel) {
            mouse = mouse.child(muted(trf(
                "Windows : vitesse du pointeur {0}/20, accélération {1}",
                &[speed.to_string(), if accel { tr("activée") } else { tr("désactivée") }.to_string()],
            )));
            if accel {
                mouse = mouse.child(colored(
                    tr("L'accélération Windows fausse la visée dans les jeux sans entrée brute : désactivez « Améliorer la précision du pointeur »."),
                    pal().warn,
                ));
            }
        }

        let range = card()
            .child(caption(tr("Plage de recherche (cm pour 360°)")))
            .child(setting(
                tr("Minimum"),
                "",
                Self::number(
                    "min",
                    format!("{:.0} cm", s.min_cm),
                    cx,
                    |s| s.min_cm = (s.min_cm - 1.0).max(5.0),
                    |s| {
                        s.min_cm = (s.min_cm + 1.0).min(100.0);
                        s.max_cm = s.max_cm.max(s.min_cm * 1.5);
                    },
                ),
            ))
            .child(setting(
                tr("Maximum"),
                "",
                Self::number(
                    "max",
                    format!("{:.0} cm", s.max_cm),
                    cx,
                    |s| s.max_cm = (s.max_cm - 1.0).max(s.min_cm * 1.5),
                    |s| s.max_cm = (s.max_cm + 1.0).min(200.0),
                ),
            ));

        let data = card()
            .child(caption(tr("Vos données")))
            .child(muted(trf("Données : {0}", &[core.path.display().to_string()])))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        act("data-export", tr("Exporter"), cx, |v| v.core.export_data())
                            .icon(IconName::Download)
                            .small()
                            .outline(),
                    )
                    .child(
                        confirm(
                            "data-import",
                            tr("Importer"),
                            tr("Importer").to_string(),
                            tr("Les réglages, mesures et journal actuels seront remplacés par le fichier exporté.").to_string(),
                            cx,
                            |v| v.core.import_data(),
                        )
                        .icon(IconName::Upload)
                        .small()
                        .outline(),
                    )
                    .child(Button::new("data-open").label(tr("Ouvrir le dossier")).small().outline().on_click(cx.listener(
                        |v, _, _, _| {
                            if let Some(dir) = v.core.path.parent() {
                                let _ = std::process::Command::new("explorer").arg(dir).spawn();
                            }
                        },
                    ))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        confirm(
                            "clear",
                            tr("Effacer toutes les mesures"),
                            tr("Effacer toutes les mesures").to_string(),
                            tr("Les blocs mesurés seront supprimés. Vos réglages sont conservés.").to_string(),
                            cx,
                            |v| {
                                v.core.store.blocks.clear();
                                v.core.changed();
                            },
                        )
                        .small()
                        .outline(),
                    )
                    .child(
                        confirm(
                            "reset",
                            tr("Réinitialiser l'application"),
                            tr("Réinitialiser l'application").to_string(),
                            tr("Tout sera effacé : réglages, mesures et journal.").to_string(),
                            cx,
                            |v| v.core.reset_all(),
                        )
                        .small()
                        .danger(),
                    ),
            );

        let mut keys = card().child(caption(tr("Raccourcis clavier")));
        for (i, page) in PAGES.iter().enumerate() {
            keys = keys.child(setting(page.title(), "", pill(format!("Ctrl+{}", i + 1), pal().muted)));
        }
        keys = keys
            .child(setting(tr("Démarrer une session"), "", pill("Ctrl+N", pal().muted)))
            .child(setting(tr("Rescanner ce PC"), "", pill("F5", pal().muted)))
            .child(setting(tr("Réduire le menu (Ctrl+B)"), "", pill("Ctrl+B", pal().muted)));

        let modes = h_flex().gap_1().children(
            [(update::AUTOMATIC, tr("Automatiques")), (update::NOTIFY, tr("Me prévenir")), (update::OFF, tr("Désactivées"))]
                .into_iter()
                .map(|(mode, name)| {
                    let b = act(("updates", mode as usize), name, cx, move |v| v.core.set_update_mode(mode)).small();
                    if s.updates == mode {
                        b.primary()
                    } else {
                        b.outline()
                    }
                }),
        );
        let state = match &core.updater.status {
            UpdateStatus::Idle => String::new(),
            UpdateStatus::Checking => tr("Recherche en cours...").to_string(),
            UpdateStatus::UpToDate => tr("Vous avez la dernière version.").to_string(),
            UpdateStatus::Available(r) => trf("Version {0} disponible.", std::slice::from_ref(&r.version)),
            UpdateStatus::Downloading(v) => trf("Téléchargement de la version {0}...", std::slice::from_ref(v)),
            UpdateStatus::Ready(r) => trf("Version {0} prête à être installée.", std::slice::from_ref(&r.version)),
            UpdateStatus::Failed(e) => e.clone(),
        };
        let mut buttons = h_flex().gap_2().child(
            Button::new("check-updates")
                .label(tr("Rechercher les mises à jour"))
                .small()
                .outline()
                .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.check_updates(cx))),
        );
        match &core.updater.status {
            UpdateStatus::Available(_) => {
                buttons =
                    buttons.child(act("update-get", tr("Télécharger"), cx, |v| v.core.updater.download()).small().primary());
            }
            UpdateStatus::Ready(_) => {
                buttons = buttons.child(
                    Button::new("update-restart")
                        .label(tr("Redémarrer et installer"))
                        .small()
                        .primary()
                        .on_click(cx.listener(|v, _: &ClickEvent, _, cx| v.restart_to_update(cx))),
                );
            }
            _ => {}
        }
        let updates = card()
            .child(caption(tr("Mises à jour")))
            .child(setting(
                tr("Installation"),
                tr("Automatiques : la nouvelle version est téléchargée puis installée à la fermeture."),
                modes,
            ))
            .child(muted(state))
            .child(buttons);

        let about = card()
            .child(caption(tr("À propos")))
            .child(strong(format!("Sens Finder {}", env!("CARGO_PKG_VERSION"))))
            .child(muted(tr("Logiciel libre et gratuit, sous licence MIT.")))
            .child(muted(tr("Vos mesures restent sur ce PC. Seule la recherche de mises à jour contacte GitHub.")))
            .child(muted(tr("Sens Finder n'est affilié à aucun jeu ni éditeur.")))
            .child(h_flex().child(
                Button::new("repo").label(tr("Code source et signalement de problèmes")).small().outline().on_click(
                    |_, _, cx| {
                        cx.open_url(env!("CARGO_PKG_REPOSITORY"));
                    },
                ),
            ));

        [appearance, mouse, range, updates, data, keys, about].into_iter().map(IntoElement::into_any_element).collect()
    }
}
