//! Interface de l'application, construite avec GPUI Kit : panneau de réglages, onglets
//! Résultats / Mes jeux / Historique, et graphiques dessinés sur des canevas.

use crate::crosshair::{Crosshair, COLORS, STYLES};
use crate::games::{self, GameReport};
use crate::i18n::{self, tr_dyn};
use crate::i18n::{tr, trf};
use crate::optimizer::{Block, Rec, TimeModel};
use crate::state::{Core, Settings, GAMES};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{h_flex, v_flex, Sizable, Theme, ThemeMode};
use gpui_kit::*;
use std::time::Duration;

/// Couleurs d'un thème.
struct Palette {
    name: &'static str,
    accent: u32,
    primary: u32,
    primary_hover: u32,
    bg: u32,
    panel: u32,
    card: u32,
    border: u32,
}

const PALETTES: [Palette; 4] = [
    Palette {
        name: "Nuit",
        accent: 0x6EAAFF,
        primary: 0x2E68C4,
        primary_hover: 0x3A78D6,
        bg: 0x0D1118,
        panel: 0x121721,
        card: 0x181E2A,
        border: 0x2A3344,
    },
    Palette {
        name: "Aurore",
        accent: 0x5EE6C5,
        primary: 0x1C8C75,
        primary_hover: 0x23A58A,
        bg: 0x0B1312,
        panel: 0x101B19,
        card: 0x152320,
        border: 0x25403A,
    },
    Palette {
        name: "Braise",
        accent: 0xFF9A62,
        primary: 0xC4562A,
        primary_hover: 0xD96635,
        bg: 0x140F0D,
        panel: 0x1B1412,
        card: 0x241B18,
        border: 0x43302A,
    },
    Palette {
        name: "Orchidée",
        accent: 0xC79BFF,
        primary: 0x7446C4,
        primary_hover: 0x8656DA,
        bg: 0x100E17,
        panel: 0x171421,
        card: 0x1F1B2D,
        border: 0x383152,
    },
];

static THEME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn pal() -> &'static Palette {
    &PALETTES[THEME.load(std::sync::atomic::Ordering::Relaxed) % PALETTES.len()]
}

const MUTED: u32 = 0x8C97AC;
const TEXT: u32 = 0xE0E5EF;
const GOOD: u32 = 0x5CDC82;
const WARN: u32 = 0xFFBE5A;
const BAD: u32 = 0xFF826E;
const ORANGE: u32 = 0xFFAA5A;
const WHITE: u32 = 0xFFFFFF;

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

// ---------- briques d'affichage ----------

fn card() -> Div {
    v_flex().w_full().p_4().gap_2().rounded(px(10.)).border_1().border_color(c(pal().border)).bg(c(pal().card))
}

fn caption(text: &str) -> Div {
    div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child(text.to_uppercase())
}

fn muted(text: impl Into<SharedString>) -> Div {
    div().text_sm().text_color(c(MUTED)).child(text.into())
}

fn strong(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

fn colored(text: impl Into<SharedString>, color: u32) -> Div {
    div().text_color(c(color)).child(text.into())
}

/// Étiquette colorée arrondie (état, compteur).
fn pill(text: impl Into<SharedString>, color: u32) -> Div {
    div().px_2().py_0p5().rounded(px(12.)).text_xs().text_color(c(color)).bg(c(color).opacity(0.16)).child(text.into())
}

/// Ligne de tableau à colonnes de largeur fixe : (texte, largeur, gras).
fn row(cells: Vec<(String, f32, bool)>) -> Div {
    h_flex().gap_3().children(cells.into_iter().map(|(text, w, bold)| {
        let cell = div().w(px(w)).child(text);
        if bold {
            cell.font_weight(FontWeight::SEMIBOLD)
        } else {
            cell
        }
    }))
}

fn pct(v: Option<f64>) -> String {
    v.map_or("-".to_string(), |x| format!("{:.0} %", x * 100.0))
}

pub struct SensView {
    core: Core,
    tab: usize,
    advanced: bool,
    show_blocks: bool,
    notice: Option<String>,
    s_blocks: Entity<SliderState>,
    s_flick: Entity<SliderState>,
    s_track: Entity<SliderState>,
    s_style: Entity<SliderState>,
    _subs: Vec<Subscription>,
}

/// Bouton dont le clic modifie la vue puis la redessine.
fn act(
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

impl SensView {
    fn new(cx: &mut Context<Self>) -> Self {
        let core = Core::new();
        THEME.store(core.store.settings.theme as usize, std::sync::atomic::Ordering::Relaxed);
        apply_theme(cx);
        let s = core.store.settings.clone();
        let slider = |min: f32, max: f32, step: f32, value: f32, cx: &mut Context<Self>| {
            cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value))
        };
        let s_blocks = slider(4., 20., 1., s.n_blocks as f32, cx);
        let s_flick = slider(8., 30., 1., s.flick_dur as f32, cx);
        let s_track = slider(5., 20., 1., s.track_dur as f32, cx);
        let s_style = slider(0., 100., 5., (s.w_flick * 100.0) as f32, cx);
        let bind = |state: &Entity<SliderState>, set: fn(&mut Settings, f64), cx: &mut Context<Self>| {
            cx.subscribe(state, move |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    set(&mut this.core.store.settings, value.start() as f64);
                    this.core.changed();
                    cx.notify();
                }
            })
        };
        let subs = vec![
            bind(&s_blocks, |s, v| s.n_blocks = v.round() as u32, cx),
            bind(&s_flick, |s, v| s.flick_dur = v.round(), cx),
            bind(&s_track, |s, v| s.track_dur = v.round(), cx),
            bind(&s_style, |s, v| s.w_flick = (v / 100.0).clamp(0.0, 1.0), cx),
        ];
        // les processus auxiliaires (test, compteur F7, mesure du DPI) répondent par messages
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let alive = this.update(cx, |this, cx| {
                if this.core.poll() {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
        // onglet initial, pour les captures d'écran et les vérifications
        let tab = std::env::var("SENSFINDER_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        SensView {
            core,
            tab,
            advanced: false,
            show_blocks: false,
            notice: None,
            s_blocks,
            s_flick,
            s_track,
            s_style,
            _subs: subs,
        }
    }

    /// Réglage numérique à boutons moins / plus.
    fn stepper(
        id: &'static str,
        label: &str,
        value: String,
        cx: &mut Context<Self>,
        dec: fn(&mut Settings),
        inc: fn(&mut Settings),
    ) -> Div {
        h_flex()
            .w_full()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(label.to_string()))
            .child(
                act((id, 0usize), "-", cx, move |v| {
                    dec(&mut v.core.store.settings);
                    v.core.changed();
                })
                .small()
                .outline(),
            )
            .child(div().w(px(84.)).text_center().font_weight(FontWeight::SEMIBOLD).child(value))
            .child(
                act((id, 1usize), "+", cx, move |v| {
                    inc(&mut v.core.store.settings);
                    v.core.changed();
                })
                .small()
                .outline(),
            )
    }

    fn slider_row(label: &str, value: String, state: &Entity<SliderState>) -> Div {
        v_flex()
            .w_full()
            .gap_1()
            .child(h_flex().justify_between().child(label.to_string()).child(strong(value)))
            .child(Slider::new(state))
    }

    // ---------- panneau de gauche ----------

    fn sidebar(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let s = &self.core.store.settings;
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(div().text_size(px(26.)).font_weight(FontWeight::BOLD).child("Sens Finder").into_any_element());
        out.push(muted(tr("La sensibilité avec laquelle vous visez le mieux")).into_any_element());

        let current = i18n::current();
        out.push(
            h_flex()
                .flex_wrap()
                .gap_1()
                .mt_2()
                .children(i18n::LANGS.iter().enumerate().map(|(i, (code, name))| {
                    let code = *code;
                    let b = act(("lang", i), *name, cx, move |v| v.core.set_language(code)).xsmall();
                    if code == current {
                        b.primary()
                    } else {
                        b.ghost()
                    }
                }))
                .into_any_element(),
        );

        let running = self.core.session.is_some();
        out.push(
            act("start", if running { tr("Session en cours...") } else { tr("Démarrer une session") }, cx, |v| {
                v.core.start_session()
            })
            .primary()
            .large()
            .w_full()
            .mt_3()
            .into_any_element(),
        );
        out.push(
            muted(trf(
                "{0} blocs au plus, environ {1} min. Arrêt automatique dès que le résultat est stable. Échap met en pause.",
                &[(s.n_blocks).to_string(), format!("{:.0}", s.session_minutes())],
            ))
            .into_any_element(),
        );

        out.push(caption(tr("Souris")).mt_4().into_any_element());
        out.push(strong(self.core.mouse.name.clone().unwrap_or_else(|| tr("Souris non identifiée").into())).into_any_element());
        out.push(
            Self::stepper(
                "dpi",
                "DPI",
                format!("{:.0}", s.dpi),
                cx,
                |s| s.dpi = (s.dpi - 50.0).max(100.0),
                |s| s.dpi = (s.dpi + 50.0).min(32000.0),
            )
            .into_any_element(),
        );
        if !self.core.mouse.dpi_note.is_empty() {
            out.push(muted(self.core.mouse.dpi_note.clone()).into_any_element());
        }
        if let (Some(speed), Some(accel)) = (self.core.mouse.win_speed, self.core.mouse.win_accel) {
            out.push(
                muted(trf(
                    "Windows : vitesse du pointeur {0}/20, accélération {1}",
                    &[(speed).to_string(), (if accel { tr("activée") } else { tr("désactivée") }).to_string()],
                ))
                .into_any_element(),
            );
            if accel {
                out.push(
                    colored(tr("L'accélération Windows fausse la visée dans les jeux sans entrée brute : désactivez « Améliorer la précision du pointeur »."), WARN)
                        .text_sm()
                        .into_any_element(),
                );
            }
        }

        out.push(caption(tr("Jeu cible")).mt_4().into_any_element());
        let target = s.target_game.clone();
        let names: Vec<String> = self.core.scan.games.iter().map(|g| g.name.clone()).collect();
        out.push(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(names.into_iter().enumerate().map(|(i, name)| {
                    let selected = name == target;
                    let pick = name.clone();
                    let b = act(("target", i), name, cx, move |v| v.core.set_target(&pick)).small();
                    if selected {
                        b.primary()
                    } else {
                        b.outline()
                    }
                }))
                .into_any_element(),
        );
        out.push(
            match s.current_cm() {
                Some(cm) => muted(trf("Sensibilité actuelle : {0} cm pour 360°", &[format!("{:.1}", cm)])),
                None => muted(tr("Sensibilité actuelle : pas encore connue")),
            }
            .into_any_element(),
        );
        out.push(
            Self::stepper(
                "fov",
                tr("Champ de vision"),
                format!("{:.0}°", s.fov),
                cx,
                |s| s.fov = (s.fov - 1.0).max(60.0),
                |s| s.fov = (s.fov + 1.0).min(130.0),
            )
            .into_any_element(),
        );

        out.push(caption(tr("Session")).mt_4().into_any_element());
        out.push(Self::slider_row(tr("Blocs"), format!("{}", s.n_blocks), &self.s_blocks).into_any_element());
        out.push(Self::slider_row(tr("Durée des flicks"), format!("{:.0} s", s.flick_dur), &self.s_flick).into_any_element());
        out.push(Self::slider_row(tr("Durée du suivi"), format!("{:.0} s", s.track_dur), &self.s_track).into_any_element());
        out.push(
            Self::slider_row(
                tr("Style de jeu"),
                trf(
                    "{0} % flicks, {1} % suivi",
                    &[format!("{:.0}", s.w_flick * 100.0), format!("{:.0}", (1.0 - s.w_flick) * 100.0)],
                ),
                &self.s_style,
            )
            .into_any_element(),
        );

        out.push(
            act(
                "advanced",
                if self.advanced { tr("Masquer les réglages avancés") } else { tr("Réglages avancés") },
                cx,
                |v| v.advanced = !v.advanced,
            )
            .ghost()
            .small()
            .mt_3()
            .into_any_element(),
        );
        if self.advanced {
            out.push(strong(tr("Plage de recherche (cm pour 360°)")).into_any_element());
            out.push(
                Self::stepper(
                    "min",
                    tr("Minimum"),
                    format!("{:.0} cm", s.min_cm),
                    cx,
                    |s| s.min_cm = (s.min_cm - 1.0).max(5.0),
                    |s| {
                        s.min_cm = (s.min_cm + 1.0).min(100.0);
                        s.max_cm = s.max_cm.max(s.min_cm * 1.5);
                    },
                )
                .into_any_element(),
            );
            out.push(
                Self::stepper(
                    "max",
                    tr("Maximum"),
                    format!("{:.0} cm", s.max_cm),
                    cx,
                    |s| s.max_cm = (s.max_cm - 1.0).max(s.min_cm * 1.5),
                    |s| s.max_cm = (s.max_cm + 1.0).min(200.0),
                )
                .into_any_element(),
            );
            out.push(strong(tr("Vérifier le DPI à la règle")).mt_2().into_any_element());
            out.push(
                Self::stepper(
                    "calib",
                    tr("Distance"),
                    format!("{:.0} cm", s.calib_cm),
                    cx,
                    |s| s.calib_cm = (s.calib_cm - 1.0).max(3.0),
                    |s| s.calib_cm = (s.calib_cm + 1.0).min(40.0),
                )
                .into_any_element(),
            );
            out.push(act("calib-go", tr("Mesurer le DPI"), cx, |v| v.core.start_calib()).small().outline().into_any_element());
            if let Some(m) = self.core.calib_result {
                out.push(div().child(trf("DPI mesuré : {0}", &[format!("{:.0}", m)])).into_any_element());
                if (m / s.dpi).ln().abs() > 0.08 {
                    out.push(
                        colored(tr("Écart notable avec le DPI affiché : corrigez-le ou refaites la mesure."), WARN)
                            .text_sm()
                            .into_any_element(),
                    );
                }
            }
            out.push(
                act("redetect", tr("Tout redétecter"), cx, |v| v.core.auto_fill()).small().outline().mt_2().into_any_element(),
            );
            out.push(muted(trf("Données : {0}", &[(self.core.path.display()).to_string()])).into_any_element());
            if !self.core.store.blocks.is_empty() {
                if self.core.confirm_reset {
                    out.push(
                        h_flex()
                            .gap_2()
                            .child(
                                act("reset-yes", tr("Confirmer la suppression"), cx, |v| {
                                    v.core.store.blocks.clear();
                                    v.core.confirm_reset = false;
                                    v.core.changed();
                                })
                                .small()
                                .danger(),
                            )
                            .child(act("reset-no", tr("Annuler"), cx, |v| v.core.confirm_reset = false).small().outline())
                            .into_any_element(),
                    );
                } else {
                    out.push(
                        act("reset", tr("Effacer toutes les mesures"), cx, |v| v.core.confirm_reset = true)
                            .small()
                            .outline()
                            .into_any_element(),
                    );
                }
            }
        }
        if let Some(e) = &self.core.save_error {
            out.push(colored(e.clone(), BAD).into_any_element());
        }
        out
    }

    // ---------- onglet Résultats ----------

    fn onboarding(&self) -> Vec<AnyElement> {
        let steps = [
            ("1", tr("Lancez une session"), tr("Chaque bloc utilise une sensibilité différente, que vous ne voyez pas. Vous enchaînez des flicks (cliquer sur des cibles) puis du suivi (rester sur une cible mobile).")),
            ("2", tr("Le modèle apprend"), tr("Après chaque bloc, il analyse vos trajectoires et vos scores, met à jour sa courbe de performance et choisit la prochaine sensibilité à essayer.")),
            ("3", tr("Appliquez le résultat"), tr("La sensibilité recommandée s'affiche ici et peut être réglée directement dans votre jeu cible. Comptez deux à trois sessions pour une estimation fiable.")),
        ];
        let mut out = vec![card()
            .child(caption(tr("Comment ça marche")))
            .children(steps.into_iter().map(|(n, title, text)| {
                h_flex().items_start().gap_3().mt_2().child(pill(n, pal().accent)).child(
                    v_flex()
                        .flex_1()
                        .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(title))
                        .child(colored(text, MUTED)),
                )
            }))
            .into_any_element()];
        let n = self.core.store.blocks.len();
        if n > 0 {
            out.push(muted(trf("{0} bloc(s) enregistré(s) : il en faut au moins 3.", &[(n).to_string()])).into_any_element());
        }
        out
    }

    fn results(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let s = &core.store.settings;
        let Some(rec) = &core.rec else { return self.onboarding() };
        let mut out: Vec<AnyElement> = Vec::new();

        // recommandation
        let ratio = rec.hi / rec.lo;
        let (conf, col) = if ratio < 1.25 && rec.n >= 20 {
            (tr("Confiance élevée"), GOOD)
        } else if ratio < 1.6 {
            (tr("Confiance moyenne"), WARN)
        } else {
            (tr("Confiance faible"), BAD)
        };
        let mut hero = card()
            .child(caption(tr("Sensibilité recommandée")))
            .child(
                h_flex()
                    .items_end()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(56.))
                            .line_height(px(60.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(c(pal().accent))
                            .child(format!("{:.1}", rec.cm)),
                    )
                    .child(v_flex().pb_1().child(div().text_size(px(19.)).child(tr("cm pour 360°"))).child(colored(
                        trf("probablement entre {0} et {1} cm", &[format!("{:.0}", rec.lo), format!("{:.0}", rec.hi)]),
                        MUTED,
                    ))),
            )
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(pill(conf, col))
                    .child(pill(trf("{0} blocs mesurés", &[(rec.n).to_string()]), MUTED))
                    .child(pill(trf("{0} % de chances d'être à ±10 %", &[format!("{:.0}", rec.p_near * 100.0)]), MUTED)),
            );
        if rec.n < 20 {
            hero = hero.child(muted(tr("Encore peu de mesures : refaites une ou deux sessions avant de vous y fier.")));
        }
        if rec.cm < s.min_cm * 1.15 || rec.cm > s.max_cm / 1.15 {
            hero = hero.child(colored(
                tr("L'optimum touche le bord de la plage de recherche : la prochaine session ira voir au-delà."),
                WARN,
            ));
        }
        out.push(hero.into_any_element());

        // jeu cible
        if !s.target_game.is_empty() {
            let mut t = card().child(caption(&trf("Dans {0}", std::slice::from_ref(&s.target_game))));
            let can_set = core.target().is_some_and(games::can_apply);
            match (core.target_value(rec.cm), core.target_value(rec.hi), core.target_value(rec.lo)) {
                (Some(v), Some(a), Some(b)) => {
                    t = t.child(
                        h_flex()
                            .items_end()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(px(34.))
                                    .line_height(px(38.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(format!("{v:.3}")),
                            )
                            .child(
                                v_flex()
                                    .child(tr("sensibilité à régler"))
                                    .child(muted(trf("entre {0} et {1}", &[format!("{:.3}", a), format!("{:.3}", b)]))),
                            ),
                    );
                    if can_set {
                        if core.confirm_apply {
                            t = t
                                .child(trf("Le fichier de réglages de {0} va être modifié (visée libre et visée dans la mire, dans les mêmes proportions). Une sauvegarde est faite avant. Fermez le jeu d'abord.", std::slice::from_ref(&(s.target_game))))
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .child(act("apply-yes", tr("Confirmer"), cx, |v| v.core.do_apply()).primary())
                                        .child(act("apply-no", tr("Annuler"), cx, |v| v.core.confirm_apply = false).outline()),
                                );
                        } else {
                            let mut buttons = h_flex().gap_2().child(
                                act(
                                    "apply",
                                    trf("Régler {0} sur {1}", &[(s.target_game).to_string(), format!("{:.3}", v)]),
                                    cx,
                                    |v| v.core.confirm_apply = true,
                                )
                                .primary()
                                .large(),
                            );
                            if core.measure.is_none() {
                                buttons = buttons.child(
                                    act("remeasure", tr("Refaire la mesure du tour (F7)"), cx, |v| v.core.start_measure())
                                        .outline(),
                                );
                            }
                            t = t.child(buttons);
                        }
                    }
                }
                _ => {
                    if can_set && core.measure.is_none() {
                        t = t
                            .child(trf(
                                "Pour régler {0} il manque une seule mesure : un tour complet en jeu avec votre réglage actuel.",
                                std::slice::from_ref(&(s.target_game)),
                            ))
                            .child(
                                h_flex().child(
                                    act(
                                        "measure",
                                        trf("Mesurer un tour dans {0} (touche F7)", std::slice::from_ref(&(s.target_game))),
                                        cx,
                                        |v| v.core.start_measure(),
                                    )
                                    .primary()
                                    .large(),
                                ),
                            );
                    } else if !can_set {
                        t = t.child(muted(trf(
                            "La conversion vers le réglage de {0} n'est pas disponible pour ce jeu.",
                            std::slice::from_ref(&(s.target_game)),
                        )));
                    }
                }
            }
            if let Some(m) = &core.measure {
                t = t.child(strong(trf("Mesure d'un tour complet dans {0}", std::slice::from_ref(&(m.game)))));
                t = if m.counting {
                    t.child(colored(tr("Comptage en cours : terminez le tour, puis appuyez sur F7."), pal().accent))
                } else {
                    t.child(tr("1. Passez dans le jeu et visez un repère précis."))
                        .child(tr("2. Appuyez sur F7 (un bip confirme)."))
                        .child(tr("3. Tournez vers la droite d'un tour complet, jusqu'à revenir exactement sur le repère. Vous pouvez soulever et reposer la souris."))
                        .child(tr("4. Appuyez de nouveau sur F7."))
                };
                t = t.child(
                    h_flex().child(act("measure-stop", tr("Annuler la mesure"), cx, |v| v.core.stop_measure()).outline().small()),
                );
            }
            if let Some(m) = &core.apply_msg {
                t = t.child(muted(m.clone()));
            }
            out.push(t.into_any_element());
        } else if let Some(m) = &core.apply_msg {
            out.push(muted(m.clone()).into_any_element());
        }

        // courbe de performance
        let (data, current) = (rec.clone(), s.current_cm());
        out.push(
            card()
                .child(caption(tr("Performance selon la sensibilité")))
                .child(canvas(|b, _, _| b, move |_, b, window, cx| paint_chart(b, &data, current, window, cx)).w_full().h(px(280.)))
                .child(muted(
                    tr("Courbe : performance estimée (1.0 = votre moyenne). Bande : incertitude à 80 %. Points : blocs mesurés. Trait pointillé : votre sensibilité actuelle."),
                ))
                .into_any_element(),
        );

        out.push(self.trajectories(rec));

        let mut bias = card().child(caption(tr("Analyse de vos flicks")));
        bias = match &core.bias {
            Some(b) => {
                let dir = if b.mean_bias > 0.0 { tr("dépasse la cible") } else { tr("s'arrête avant la cible") };
                let trend = match b.zero {
                    Some(z) if z >= s.min_cm && z <= s.max_cm => trf(
                        "Ce biais dépend de la sensibilité et s'annule vers {0} cm pour 360° : un indice indépendant du score.",
                        &[format!("{:.0}", z)],
                    ),
                    _ if b.significant => trf(
                        "Le biais varie avec la sensibilité (pente {0}) mais ne s'annule pas dans la plage testée.",
                        &[format!("{:+.2}", b.slope)],
                    ),
                    _ => {
                        trf("Pas de lien net entre ce biais et la sensibilité pour l'instant ({0} blocs).", &[(b.n).to_string()])
                    }
                };
                bias.child(trf(
                    "En moyenne, votre premier mouvement {0} de {1} % de la distance.",
                    &[(dir).to_string(), format!("{:.0}", b.mean_bias.abs() * 100.0)],
                ))
                .child(muted(trend))
            }
            None => bias.child(muted(tr("Disponible à partir de 6 blocs avec flicks."))),
        };
        out.push(bias.into_any_element());

        // autres jeux
        let mut conv = card().child(caption(&trf("Équivalent dans d'autres jeux ({0} DPI)", &[format!("{:.0}", s.dpi)]))).child(
            row(vec![
                (tr("Jeu").into(), 290., false),
                (tr("Recommandée").into(), 120., false),
                (tr("Fourchette").into(), 200., false),
            ])
            .text_sm()
            .text_color(c(MUTED)),
        );
        for (name, yaw) in GAMES {
            let f = |cm: f64| 360.0 * 2.54 / (cm * s.dpi * yaw);
            conv = conv.child(row(vec![
                (tr_dyn(name), 290., false),
                (format!("{:.3}", f(rec.cm)), 120., true),
                (trf("{0} à {1}", &[format!("{:.3}", f(rec.hi)), format!("{:.3}", f(rec.lo))]), 200., false),
            ]));
        }
        out.push(conv.into_any_element());

        // blocs mesurés
        let n_blocks = core.store.blocks.len();
        let mut blocks = card().child(
            h_flex().child(
                act(
                    "blocks-toggle",
                    if self.show_blocks {
                        trf("Masquer les blocs mesurés ({0})", &[(n_blocks).to_string()])
                    } else {
                        trf("Voir les blocs mesurés ({0})", &[(n_blocks).to_string()])
                    },
                    cx,
                    |v| v.show_blocks = !v.show_blocks,
                )
                .ghost()
                .small(),
            ),
        );
        if self.show_blocks {
            let widths = [40., 70., 110., 90., 70., 70., 90., 100., 70.];
            let head = [
                "#",
                "cm/360",
                tr("Flicks (bits/s)"),
                tr("Précision"),
                tr("Suivi"),
                tr("Écart"),
                tr("Rectitude"),
                tr("Corrections"),
                tr("Score"),
            ];
            blocks = blocks.child(
                row(head.iter().zip(widths).map(|(h, w)| (h.to_string(), w, false)).collect()).text_sm().text_color(c(MUTED)),
            );
            for (i, b) in core.store.blocks.iter().enumerate().rev() {
                let cells = vec![
                    format!("{}", i + 1),
                    format!("{:.1}", b.cm),
                    b.tp.map_or("-".to_string(), |x| format!("{x:.2}")),
                    pct(b.acc),
                    pct(b.track),
                    b.bias.map_or("-".to_string(), |x| format!("{:+.0} %", x * 100.0)),
                    pct(b.eff),
                    b.corr.map_or("-".to_string(), |x| format!("{x:.1}")),
                    core.scores.get(i).copied().flatten().map_or("-".to_string(), |x| format!("{x:.2}")),
                ];
                blocks = blocks.child(
                    row(cells.into_iter().zip(widths).map(|(t, w)| (t, w, false)).collect()).items_center().child(
                        act(("del", i), tr("Supprimer"), cx, move |v| {
                            if i < v.core.store.blocks.len() {
                                v.core.store.blocks.remove(i);
                                v.core.changed();
                            }
                        })
                        .xsmall()
                        .ghost(),
                    ),
                );
            }
        }
        out.push(blocks.into_any_element());
        out
    }

    fn trajectories(&self, rec: &Rec) -> AnyElement {
        let core = &self.core;
        let mut t = card().child(caption(tr("Trajectoires du viseur")));
        let with: Vec<&Block> = core.store.blocks.iter().filter(|b| b.eff.is_some()).collect();
        if with.is_empty() {
            return t
                .child(muted(
                    tr("Les trajectoires sont enregistrées à partir de la prochaine session. Elles guident alors la recherche : la durée du premier mouvement et celle des corrections indiquent où se trouve la meilleure sensibilité."),
                ))
                .into_any_element();
        }
        match &core.time_model {
            Some(m) => {
                t = t.child(
                    h_flex()
                        .items_end()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(26.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(c(pal().accent))
                                .child(format!("{:.1} cm", m.cm_star)),
                        )
                        .child(v_flex().child(tr("meilleure sensibilité d'après vos trajectoires")).child(muted(trf(
                            "là où premier mouvement + corrections prennent le moins de temps ({0} ms), sur {1} blocs",
                            &[format!("{:.0}", m.total(m.cm_star) * 1000.0), (m.n).to_string()],
                        )))),
                );
                t = if (m.cm_star / rec.cm).ln().abs() < 1.15f64.ln() {
                    t.child(colored(
                        tr("Les trajectoires et le score désignent la même zone : la recommandation est solide."),
                        GOOD,
                    ))
                } else {
                    t.child(muted(
                        tr("Cette estimation sert de point de départ au modèle, qui la corrige ensuite avec vos scores réels : la recommandation en haut de page combine les deux."),
                    ))
                };
                let pts: Vec<(f64, f64, f64)> = with.iter().filter_map(|b| Some((b.cm, b.ballistic?, b.settle?))).collect();
                let model = m.clone();
                t = t
                    .child(
                        canvas(|b, _, _| b, move |_, b, window, cx| paint_time_chart(b, &pts, &model, window, cx))
                            .w_full()
                            .h(px(200.)),
                    )
                    .child(
                        h_flex()
                            .gap_4()
                            .text_sm()
                            .child(colored(tr("Premier mouvement"), pal().accent))
                            .child(colored(tr("Corrections"), WARN))
                            .child(colored("Total", WHITE))
                            .child(colored(tr("(ms par cible, selon la sensibilité)"), MUTED)),
                    );
            }
            None => {
                t = t.child(muted(trf("Le modèle des trajectoires s'active après 5 blocs enregistrés avec trajectoires, à des sensibilités assez différentes ({0} pour l'instant). Tant qu'il est inactif, la recherche se guide sur le score seul.", &[(core.store.blocks.iter().filter(|b| b.ballistic.is_some()).count()).to_string()])));
            }
        }

        let groups: [(&str, Vec<&Block>); 3] = [
            (tr("Plus rapide"), with.iter().copied().filter(|b| b.cm < rec.cm / 1.15).collect()),
            (
                tr("Près de la recommandation"),
                with.iter().copied().filter(|b| (b.cm / rec.cm).ln().abs() <= 1.15f64.ln()).collect(),
            ),
            (tr("Plus lent"), with.iter().copied().filter(|b| b.cm > rec.cm * 1.15).collect()),
        ];
        let avg = |g: &[&Block], f: fn(&Block) -> Option<f64>| {
            let v: Vec<f64> = g.iter().filter_map(|b| f(b)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        let metrics: [(&str, fn(&Block) -> Option<f64>, fn(f64) -> String); 6] = [
            (tr("Rectitude du trajet"), |b| b.eff, |v| format!("{:.0} %", v * 100.0)),
            (tr("Corrections par cible"), |b| b.corr, |v| format!("{v:.2}")),
            (tr("Écart du premier mouvement"), |b| b.bias, |v| format!("{:+.0} %", v * 100.0)),
            (tr("Stabilisation avant le clic"), |b| b.settle, |v| format!("{:.0} ms", v * 1000.0)),
            (tr("Temps de réaction"), |b| b.react, |v| format!("{:.0} ms", v * 1000.0)),
            (tr("Erreur moyenne en suivi"), |b| b.track_err, |v| format!("{v:.2}°")),
        ];
        let mut head = vec![(String::new(), 230., false)];
        head.extend(groups.iter().map(|(name, g)| (format!("{name} ({})", g.len()), 220., false)));
        t = t.child(row(head).text_sm().text_color(c(MUTED)).mt_2());
        for (label, get, show) in metrics {
            let mut cells = vec![(label.to_string(), 230., false)];
            for (i, (_, g)) in groups.iter().enumerate() {
                cells.push((avg(g, get).map_or("-".to_string(), show), 220., i == 1));
            }
            t = t.child(row(cells));
        }
        t = t.child(h_flex().gap_3().mt_2().children(groups.iter().map(|(name, g)| {
            // les deux blocs les plus récents du groupe
            let paths: Vec<Vec<[f32; 2]>> = g.iter().rev().take(2).flat_map(|b| b.paths.iter().cloned()).collect();
            v_flex()
                .flex_1()
                .gap_1()
                .child(muted(name.to_string()))
                .child(canvas(|b, _, _| b, move |_, b, window, cx| paint_paths(b, &paths, window, cx)).w_full().h(px(130.)))
        })));
        t.child(muted(
            tr("Chaque trait est un flick, ramené à la même échelle : départ à gauche, cible dans le cercle. Un trait qui dépasse le cercle puis revient est un dépassement ; un trait qui s'arrête avant puis repart est un mouvement trop court."),
        ))
        .into_any_element()
    }

    // ---------- onglet Mes jeux ----------

    fn game_card(&self, i: usize, g: &GameReport, cx: &mut Context<Self>) -> AnyElement {
        let core = &self.core;
        let s = &core.store.settings;
        let mut head = h_flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child(g.name.clone()));
        if g.name == s.target_game {
            head = head.child(pill(tr("jeu cible"), pal().accent));
        }
        head = head.child(if g.installed {
            pill(tr("installé"), GOOD)
        } else {
            pill(tr("réglages seuls, jeu absent de ce PC"), MUTED)
        });
        if !g.verified {
            head = head.child(pill(tr("format non contrôlé, à vérifier en jeu"), WARN));
        }
        let mut t = card().child(head);
        for sec in &g.sections {
            t = t.child(colored(tr_dyn(sec.title), pal().accent).font_weight(FontWeight::SEMIBOLD).mt_1());
            for (k, v) in &sec.items {
                t = t.child(h_flex().gap_3().child(div().w(px(430.)).child(k.clone())).child(strong(v.clone())));
            }
        }
        match core.game_cm(g) {
            Some(cm) => {
                let name = g.name.clone();
                let mut line = h_flex()
                    .items_center()
                    .gap_3()
                    .mt_1()
                    .child(trf("Soit {0} cm pour 360° à {1} DPI.", &[format!("{:.1}", cm), format!("{:.0}", s.dpi)]));
                if g.name != s.target_game {
                    line = line.child(
                        act(("use-game", i), tr("Choisir comme jeu cible"), cx, move |v| v.core.set_target(&name))
                            .small()
                            .outline(),
                    );
                }
                t = t.child(line);
                if let (Some(rec), Some(v)) = (&core.rec, g.hip_value) {
                    t = t.child(strong(trf(
                        "Réglage recommandé : {0} (entre {1} et {2})",
                        &[
                            format!("{:.3}", v * cm / rec.cm),
                            format!("{:.3}", v * cm / rec.hi),
                            format!("{:.3}", v * cm / rec.lo),
                        ],
                    )));
                    if let Some(a) = g.ads_value {
                        t = t.child(trf(
                            "Visée dans la mire, en gardant le même rapport qu'aujourd'hui : {0}",
                            &[format!("{:.3}", a * cm / rec.cm)],
                        ));
                    }
                }
            }
            None if g.hip_value.is_some() => {
                let name = g.name.clone();
                let mut line = h_flex().items_center().gap_3().mt_1().child(muted(
                    tr("Distance pour 360° pas encore mesurée : choisissez ce jeu comme cible, puis « Mesurer un tour » dans l'onglet Résultats."),
                ));
                if g.name != s.target_game {
                    line = line.child(
                        act(("use-game", i), tr("Choisir comme jeu cible"), cx, move |v| v.core.set_target(&name))
                            .small()
                            .outline(),
                    );
                }
                t = t.child(line);
            }
            None if !g.sections.is_empty() => {
                t = t.child(muted(tr("Conversion en cm pour 360° indisponible pour ce jeu.")));
            }
            None => {}
        }
        if let Some(h) = g.hfov {
            t = t.child(
                h_flex().child(
                    act(
                        ("use-fov", i),
                        trf("Utiliser ce champ de vision dans le test ({0}°)", &[format!("{:.0}", h)]),
                        cx,
                        move |v| {
                            v.core.store.settings.fov = h.clamp(60.0, 130.0).round();
                            v.core.changed();
                        },
                    )
                    .small()
                    .outline(),
                ),
            );
        }
        for n in &g.notes {
            t = t.child(muted(n.clone()));
        }
        for f in &g.files {
            t = t.child(muted(trf("Source : {0}", std::slice::from_ref(f))));
        }
        t.into_any_element()
    }

    fn games_tab(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let mut out: Vec<AnyElement> = Vec::new();
        out.push(
            h_flex()
                .gap_2()
                .child(act("rescan", tr("Rescanner ce PC"), cx, |v| v.core.rescan()).outline())
                .child(act("export", tr("Exporter le rapport (.txt)"), cx, |v| v.core.export_report()).outline())
                .into_any_element(),
        );
        if let Some(m) = &core.report_msg {
            out.push(muted(m.clone()).into_any_element());
        }
        out.push(
            muted(trf(
                "Réglages lus dans les fichiers des jeux, sans les modifier. Bibliothèques Steam : {0}",
                &[(if core.scan.libraries.is_empty() {
                    tr("aucune trouvée").to_string()
                } else {
                    core.scan.libraries.join(", ")
                })
                .to_string()],
            ))
            .into_any_element(),
        );
        if core.scan.games.is_empty() {
            out.push(card().child(tr("Aucun jeu de tir pris en charge n'a été trouvé sur ce PC.")).into_any_element());
        }
        for (i, g) in core.scan.games.iter().enumerate() {
            out.push(self.game_card(i, g, cx));
        }
        if !core.scan.others.is_empty() {
            out.push(
                card()
                    .child(caption(&trf(
                        "Autres jeux Steam installés, sans import ({0})",
                        &[(core.scan.others.len()).to_string()],
                    )))
                    .child(core.scan.others.join(", "))
                    .child(muted(tr("Si l'un d'eux est un jeu de tir, son import peut être ajouté.")))
                    .into_any_element(),
            );
        }
        out
    }

    // ---------- onglet Viseur ----------

    fn edit_crosshair(&mut self, edit: impl FnOnce(&mut Crosshair)) {
        edit(&mut self.core.store.settings.crosshair);
        let x = &mut self.core.store.settings.crosshair;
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
        h_flex()
            .items_center()
            .gap_2()
            .child(div().w(px(220.)).child(label.to_string()))
            .child(
                act((id, 0usize), "-", cx, move |v| v.edit_crosshair(|x| *field(x) = field(x).saturating_sub(1)))
                    .small()
                    .outline(),
            )
            .child(div().w(px(48.)).text_center().child(format!("{value}")))
            .child(
                act((id, 1usize), "+", cx, move |v| v.edit_crosshair(|x| *field(x) = field(x).saturating_add(1)))
                    .small()
                    .outline(),
            )
    }

    fn crosshair_tab(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let x = self.core.store.settings.crosshair;
        let preview = card()
            .child(caption(tr("Aperçu")))
            .child(canvas(|b, _, _| b, move |_, b, window, _| paint_crosshair(b, &x, window)).w_full().h(px(200.)));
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
                .border_color(c(if x.color == color { WHITE } else { pal().border }))
                .cursor_pointer()
                .on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                    v.edit_crosshair(|x| x.color = color);
                    cx.notify();
                }))
        }));
        let shape = card()
            .child(caption(tr("Forme")))
            .child(styles)
            .child(caption(tr("Couleur")).mt_2())
            .child(colors)
            .child(Self::crosshair_stepper("len", tr("Longueur ou rayon"), x.length, cx, |x| &mut x.length).mt_2())
            .child(Self::crosshair_stepper("thick", tr("Épaisseur"), x.thickness, cx, |x| &mut x.thickness))
            .child(Self::crosshair_stepper("gap", tr("Écart au centre"), x.gap, cx, |x| &mut x.gap))
            .child(Self::crosshair_stepper("dotsize", tr("Taille du point"), x.dot, cx, |x| &mut x.dot))
            .child(
                h_flex().child(
                    act(
                        "outline",
                        if x.outline { tr("Contour noir : activé") } else { tr("Contour noir : désactivé") },
                        cx,
                        |v| v.edit_crosshair(|x| x.outline = !x.outline),
                    )
                    .small()
                    .outline(),
                ),
            );
        let code = x.code();
        let copy = code.clone();
        let mut share = card().child(caption(tr("Code de partage"))).child(strong(code)).child(
            h_flex()
                .gap_2()
                .child(Button::new("copy").label(tr("Copier le code")).small().primary().on_click(cx.listener(
                    move |v, _: &ClickEvent, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                        v.notice = Some(tr("Code copié.").to_string());
                        cx.notify();
                    },
                )))
                .child(Button::new("paste").label(tr("Coller un code")).small().outline().on_click(cx.listener(
                    |v, _: &ClickEvent, _, cx| {
                        match cx.read_from_clipboard().and_then(|i| i.text()).and_then(|t| Crosshair::parse(&t)) {
                            Some(new) => {
                                v.edit_crosshair(|x| *x = new);
                                v.notice = Some(tr("Viseur appliqué.").to_string());
                            }
                            None => v.notice = Some(tr("Le presse-papiers ne contient pas de code de viseur.").to_string()),
                        }
                        cx.notify();
                    },
                )))
                .child(
                    act("default-x", tr("Viseur par défaut"), cx, |v| v.edit_crosshair(|x| *x = Crosshair::default()))
                        .small()
                        .ghost(),
                ),
        );
        if let Some(n) = &self.notice {
            share = share.child(muted(n.clone()));
        }
        vec![preview.into_any_element(), shape.into_any_element(), share.into_any_element()]
    }

    // ---------- onglet Réglages ----------

    fn settings_tab(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.core.store.settings.theme as usize;
        let themes =
            card().child(caption(tr("Thème"))).child(h_flex().gap_2().children(PALETTES.iter().enumerate().map(|(i, p)| {
                let b = Button::new(("theme", i)).label(tr_dyn(p.name)).on_click(cx.listener(move |v, _: &ClickEvent, _, cx| {
                    v.core.store.settings.theme = i as u8;
                    v.core.save();
                    THEME.store(i, std::sync::atomic::Ordering::Relaxed);
                    apply_theme(cx);
                    cx.notify();
                }));
                if theme == i {
                    b.primary()
                } else {
                    b.outline()
                }
            })));
        let mut data = card()
            .child(caption(tr("Vos données")))
            .child(muted(trf("Données : {0}", &[self.core.path.display().to_string()])))
            .child(
                h_flex()
                    .gap_2()
                    .child(act("data-export", tr("Exporter"), cx, |v| v.core.export_data()).small().outline())
                    .child(act("data-import", tr("Importer"), cx, |v| v.core.import_data()).small().outline())
                    .child(Button::new("data-open").label(tr("Ouvrir le dossier")).small().outline().on_click(cx.listener(
                        |v, _: &ClickEvent, _, _| {
                            if let Some(dir) = v.core.path.parent() {
                                let _ = std::process::Command::new("explorer").arg(dir).spawn();
                            }
                        },
                    ))),
            );
        data = if self.core.confirm_reset {
            data.child(
                h_flex()
                    .gap_2()
                    .child(act("all-yes", tr("Tout effacer, confirmer"), cx, |v| v.core.reset_all()).small().danger())
                    .child(act("all-no", tr("Annuler"), cx, |v| v.core.confirm_reset = false).small().outline()),
            )
        } else {
            data.child(
                h_flex()
                    .child(act("all", tr("Réinitialiser l'application"), cx, |v| v.core.confirm_reset = true).small().ghost()),
            )
        };
        if let Some(m) = &self.core.report_msg {
            data = data.child(muted(m.clone()));
        }
        let about = card()
            .child(caption(tr("À propos")))
            .child(strong(format!("Sens Finder {}", env!("CARGO_PKG_VERSION"))))
            .child(muted(tr("Logiciel libre et gratuit, sous licence MIT.")))
            .child(muted(tr("Rien n'est envoyé sur Internet : vos mesures restent sur ce PC.")))
            .child(muted(tr("Sens Finder n'est affilié à aucun jeu ni éditeur.")))
            .child(h_flex().child(
                Button::new("repo").label(tr("Code source et signalement de problèmes")).small().outline().on_click(
                    |_, _, cx| {
                        cx.open_url(env!("CARGO_PKG_REPOSITORY"));
                    },
                ),
            ));
        vec![themes.into_any_element(), data.into_any_element(), about.into_any_element()]
    }

    // ---------- onglet Historique ----------

    fn history_tab(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let core = &self.core;
        let mut out: Vec<AnyElement> = Vec::new();
        if let Some(m) = &core.apply_msg {
            out.push(div().child(m.clone()).into_any_element());
        }
        if core.store.history.is_empty() {
            out.push(
                card()
                    .child(caption("Journal"))
                    .child(tr("Rien pour l'instant. Chaque session terminée et chaque réglage appliqué dans un jeu apparaîtront ici, avec de quoi revenir en arrière."))
                    .into_any_element(),
            );
            return out;
        }
        for (i, e) in core.store.history.iter().enumerate().rev() {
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
                    t.child(h_flex().child(
                        act(("restore", i), tr("Restaurer l'état d'avant"), cx, move |v| v.core.do_restore(i)).small().outline(),
                    ))
                } else {
                    t.child(muted(tr("Sauvegarde introuvable : restauration impossible.")))
                };
            }
            out.push(t.into_any_element());
        }
        out
    }
}

impl Render for SensView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let side = self.sidebar(cx);
        let content = match self.tab {
            0 => self.results(cx),
            1 => self.games_tab(cx),
            2 => self.crosshair_tab(cx),
            3 => self.history_tab(cx),
            _ => self.settings_tab(cx),
        };
        let (n_games, n_history) = (self.core.scan.games.len(), self.core.store.history.len());
        h_flex()
            .size_full()
            .items_start()
            .bg(c(pal().bg))
            .text_color(c(TEXT))
            .text_size(px(15.))
            .child(
                div()
                    .w(px(350.))
                    .h_full()
                    .flex_shrink_0()
                    .bg(c(pal().panel))
                    .overflow_hidden()
                    .child(v_flex().id("side").size_full().overflow_y_scrollbar().p_4().gap_2().children(side)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .h_full()
                    .min_w(px(0.))
                    .p_5()
                    .gap_3()
                    .child(
                        h_flex().child(
                            TabBar::new("tabs")
                                .segmented()
                                .selected_index(self.tab)
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    this.tab = *ix;
                                    cx.notify();
                                }))
                                .child(Tab::new().label(tr("Résultats")))
                                .child(Tab::new().label(trf("Mes jeux ({0})", &[(n_games).to_string()])))
                                .child(Tab::new().label(tr("Viseur")))
                                .child(Tab::new().label(trf("Historique ({0})", &[(n_history).to_string()])))
                                .child(Tab::new().label(tr("Réglages"))),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .w_full()
                            .overflow_hidden()
                            .child(v_flex().id("content").size_full().overflow_y_scrollbar().gap_3().pr_3().children(content)),
                    ),
            )
    }
}

// ---------- dessin des graphiques ----------

fn pt(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn stroke(window: &mut Window, pts: &[(f32, f32)], width: f32, color: Hsla) {
    if pts.len() < 2 {
        return;
    }
    let mut b = PathBuilder::stroke(px(width));
    b.move_to(pt(pts[0].0, pts[0].1));
    for p in &pts[1..] {
        b.line_to(pt(p.0, p.1));
    }
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn polygon(window: &mut Window, pts: &[(f32, f32)], color: Hsla) {
    if pts.len() < 3 {
        return;
    }
    let mut b = PathBuilder::fill();
    b.move_to(pt(pts[0].0, pts[0].1));
    for p in &pts[1..] {
        b.line_to(pt(p.0, p.1));
    }
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn rect(window: &mut Window, x0: f32, y0: f32, x1: f32, y1: f32, color: Hsla) {
    window.paint_quad(fill(Bounds { origin: pt(x0, y0), size: size(px(x1 - x0), px(y1 - y0)) }, color));
}

fn circle_points(x: f32, y: f32, r: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|i| i as f32 / n as f32 * std::f32::consts::TAU).map(|a| (x + r * a.cos(), y + r * a.sin())).collect()
}

fn dot(window: &mut Window, x: f32, y: f32, r: f32, color: Hsla) {
    polygon(window, &circle_points(x, y, r, 14), color);
}

fn ring(window: &mut Window, x: f32, y: f32, r: f32, width: f32, color: Hsla) {
    let mut pts = circle_points(x, y, r, 28);
    pts.push(pts[0]);
    stroke(window, &pts, width, color);
}

/// Texte ancré : `ax` et `ay` valent 0 (début), 0,5 (centre) ou 1 (fin).
#[allow(clippy::too_many_arguments)]
fn label(window: &mut Window, cx: &mut App, text: String, x: f32, y: f32, font_size: f32, color: Hsla, ax: f32, ay: f32) {
    let text: SharedString = text.into();
    let run = TextRun { len: text.len(), font: window.text_style().font(), color, ..Default::default() };
    let line = window.text_system().shape_line(text, px(font_size), &[run], None);
    let width: f32 = line.width().into();
    let height = font_size * 1.3;
    let _ = line.paint(pt(x - width * ax, y - height * ay), px(height), TextAlign::Left, None, window, cx);
}

/// Aperçu du viseur au centre, à l'échelle de l'écran de test.
fn paint_crosshair(b: Bounds<Pixels>, x: &Crosshair, window: &mut Window) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    rect(window, ox, oy, ox + w, oy + h, c(0x0E121A));
    let (cx_, cy_) = (ox + w / 2.0, oy + h / 2.0);
    let thick = x.thickness as f32;
    let color = c(x.color);
    let passes: &[(f32, Hsla)] = if x.outline { &[(2.0, c(0x000000)), (0.0, color)] } else { &[(0.0, color)] };
    for &(grow, col) in passes {
        for a in x.arms() {
            stroke(window, &[(cx_ + a[0], cy_ + a[1]), (cx_ + a[2], cy_ + a[3])], thick + grow, col);
        }
        if let Some(r) = x.circle_radius() {
            ring(window, cx_, cy_, r, thick + grow, col);
        }
        if x.has_dot() {
            dot(window, cx_, cy_, x.dot as f32 + grow / 2.0, col);
        }
    }
}

/// Courbe de performance estimée, bande d'incertitude, blocs mesurés et recommandation.
fn paint_chart(b: Bounds<Pixels>, rec: &Rec, current: Option<f64>, window: &mut Window, cx: &mut App) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let (l, t, r, bt) = (ox + 46.0, oy + 10.0, ox + w - 12.0, oy + h - 28.0);
    let n = rec.grid.len();
    if n < 2 {
        return;
    }
    let (x0, x1) = (rec.grid[0].ln(), rec.grid[n - 1].ln());
    let (mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        y0 = y0.min(rec.mu[i] - 1.28 * rec.sd[i]);
        y1 = y1.max(rec.mu[i] + 1.28 * rec.sd[i]);
    }
    for p in &rec.points {
        y0 = y0.min(p.1);
        y1 = y1.max(p.1);
    }
    let pad = (y1 - y0).max(0.05) * 0.08;
    (y0, y1) = (y0 - pad, y1 + pad);
    let sx = |cm: f64| l + ((cm.ln() - x0) / (x1 - x0)) as f32 * (r - l);
    let sy = |v: f64| bt - ((v - y0) / (y1 - y0)) as f32 * (bt - t);
    let (grid, axis, accent) = (c(pal().border), c(MUTED), c(pal().accent));

    for tick in [6.0, 8.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 80.0, 100.0, 150.0, 200.0] {
        if tick >= rec.grid[0] * 0.999 && tick <= rec.grid[n - 1] * 1.001 {
            let x = sx(tick);
            stroke(window, &[(x, t), (x, bt)], 1.0, grid);
            label(window, cx, format!("{tick:.0}"), x, bt + 4.0, 12.0, axis, 0.5, 0.0);
        }
    }
    label(window, cx, tr("cm pour 360°").into(), r, oy + h, 12.0, axis, 1.0, 1.0);
    let step = if y1 - y0 > 0.8 {
        0.2
    } else if y1 - y0 > 0.4 {
        0.1
    } else {
        0.05
    };
    let mut v = (y0 / step).ceil() * step;
    while v <= y1 {
        stroke(window, &[(l, sy(v)), (r, sy(v))], 1.0, grid);
        label(window, cx, format!("{v:.2}"), l - 6.0, sy(v), 12.0, axis, 1.0, 0.5);
        v += step;
    }

    // intervalle sur l'optimum, puis bande d'incertitude
    rect(window, sx(rec.lo), t, sx(rec.hi), bt, accent.opacity(0.10));
    let mut band: Vec<(f32, f32)> = (0..n).map(|i| (sx(rec.grid[i]), sy(rec.mu[i] + 1.28 * rec.sd[i]))).collect();
    band.extend((0..n).rev().map(|i| (sx(rec.grid[i]), sy(rec.mu[i] - 1.28 * rec.sd[i]))));
    polygon(window, &band, accent.opacity(0.22));
    let mean: Vec<(f32, f32)> = (0..n).map(|i| (sx(rec.grid[i]), sy(rec.mu[i]))).collect();
    stroke(window, &mean, 2.0, accent);

    if let Some(cur) = current.filter(|cur| *cur >= rec.grid[0] && *cur <= rec.grid[n - 1]) {
        let (x, mut y) = (sx(cur), t);
        while y < bt {
            stroke(window, &[(x, y), (x, (y + 5.0).min(bt))], 1.0, axis);
            y += 9.0;
        }
    }
    stroke(window, &[(sx(rec.cm), t), (sx(rec.cm), bt)], 1.5, accent);
    for p in &rec.points {
        if p.0 >= rec.grid[0] * 0.999 && p.0 <= rec.grid[n - 1] * 1.001 {
            dot(window, sx(p.0), sy(p.1), 3.5, c(ORANGE));
        }
    }
}

/// Durée du premier mouvement et des corrections selon la sensibilité : points mesurés,
/// courbes du modèle, et leur somme dont le minimum donne la sensibilité idéale.
fn paint_time_chart(b: Bounds<Pixels>, pts: &[(f64, f64, f64)], m: &TimeModel, window: &mut Window, cx: &mut App) {
    if pts.is_empty() {
        return;
    }
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    let (l, t, r, bt) = (ox + 46.0, oy + 8.0, ox + w - 12.0, oy + h - 24.0);
    let lo = pts.iter().map(|p| p.0).fold(m.cm_star, f64::min) * 0.9;
    let hi = pts.iter().map(|p| p.0).fold(m.cm_star, f64::max) * 1.1;
    let y_max = pts.iter().map(|p| p.1 + p.2).fold(m.total(lo).max(m.total(hi)), f64::max) * 1.08;
    let sx = |cm: f64| l + ((cm / lo).ln() / (hi / lo).ln()) as f32 * (r - l);
    let sy = |v: f64| bt - (v / y_max).clamp(0.0, 1.0) as f32 * (bt - t);
    let (grid, axis) = (c(pal().border), c(MUTED));
    for i in 0..=4 {
        let v = y_max * i as f64 / 4.0;
        stroke(window, &[(l, sy(v)), (r, sy(v))], 1.0, grid);
        label(window, cx, format!("{:.0}", v * 1000.0), l - 6.0, sy(v), 12.0, axis, 1.0, 0.5);
    }
    for tick in [6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 40.0, 60.0, 80.0, 120.0] {
        if tick >= lo && tick <= hi {
            label(window, cx, format!("{tick:.0}"), sx(tick), bt + 4.0, 12.0, axis, 0.5, 0.0);
        }
    }
    label(window, cx, tr("cm pour 360°").into(), r, oy + h, 12.0, axis, 1.0, 1.0);
    let curve = |f: &dyn Fn(f64) -> f64| -> Vec<(f32, f32)> {
        (0..=60).map(|i| lo * (hi / lo).powf(i as f64 / 60.0)).map(|cm| (sx(cm), sy(f(cm)))).collect()
    };
    stroke(window, &curve(&|cm| m.ballistic(cm)), 1.5, c(pal().accent));
    stroke(window, &curve(&|cm| m.correction(cm)), 1.5, c(WARN));
    stroke(window, &curve(&|cm| m.total(cm)), 2.0, c(WHITE));
    for p in pts {
        dot(window, sx(p.0), sy(p.1), 3.0, c(pal().accent));
        dot(window, sx(p.0), sy(p.2), 3.0, c(WARN));
    }
    stroke(window, &[(sx(m.cm_star), t), (sx(m.cm_star), bt)], 1.0, c(WHITE).opacity(0.5));
}

/// Trajectoires de flicks normalisées : départ en (0, 0), cible en (1, 0).
fn paint_paths(b: Bounds<Pixels>, paths: &[Vec<[f32; 2]>], window: &mut Window, cx: &mut App) {
    let (ox, oy, w, h): (f32, f32, f32, f32) = (b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into());
    rect(window, ox, oy, ox + w, oy + h, c(0x0F131B));
    // même échelle sur les deux axes : l'axe horizontal couvre de -0,1 à 1,4
    let scale = w / 1.5;
    let (cy, half) = (oy + h / 2.0, h / 2.0);
    let at = |p: f32, q: f32| (ox + (p + 0.1).clamp(0.0, 1.5) * scale, cy - (q * scale).clamp(-half, half));
    stroke(window, &[at(-0.1, 0.0), at(1.4, 0.0)], 1.0, c(pal().border));
    let (tx, ty) = at(1.0, 0.0);
    ring(window, tx, ty, 0.07 * scale, 1.5, c(ORANGE));
    let (sx, sy) = at(0.0, 0.0);
    dot(window, sx, sy, 3.0, c(MUTED));
    if paths.is_empty() {
        label(window, cx, tr("pas encore de bloc").into(), ox + w / 2.0, cy - 16.0, 12.5, c(MUTED), 0.5, 0.5);
    }
    for path in paths {
        let pts: Vec<(f32, f32)> = path.iter().map(|p| at(p[0], p[1])).collect();
        stroke(window, &pts, 1.2, c(pal().accent).opacity(0.45));
    }
}

/// Reporte les couleurs du thème sur les composants (boutons, curseurs).
fn apply_theme(cx: &mut App) {
    // `update` propage les couleurs modifiées aux jetons que lisent les boutons
    Theme::update(cx, |theme| {
        let p = pal();
        theme.primary = c(p.primary);
        theme.primary_hover = c(p.primary_hover);
        theme.primary_active = c(p.primary);
        theme.primary_foreground = c(WHITE);
        theme.button_primary = c(p.primary);
        theme.button_primary_hover = c(p.primary_hover);
        theme.button_primary_active = c(p.primary);
        theme.button_primary_foreground = c(WHITE);
        theme.slider_bar = c(p.accent);
        theme.slider_thumb = c(WHITE);
    });
}

pub fn run() {
    application().with_assets(assets::Assets).run(|cx| {
        init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        apply_theme(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1320.), px(900.)), cx))),
            titlebar: Some(TitlebarOptions { title: Some("Sens Finder".into()), ..Default::default() }),
            window_min_size: Some(size(px(1000.), px(640.))),
            ..Default::default()
        };
        open_window(options, cx, |_, cx| cx.new(SensView::new)).detach_and_log_err(cx);
    });
}
