//! Coquille de l'application : barre de titre, navigation latérale, pages, barre d'état,
//! raccourcis clavier et notifications.

mod charts;
mod motion;
mod pages;
mod palette;
mod theme;
mod widgets;

use crate::i18n::{self, tr, trf};
use crate::state::{Core, Settings};
use crate::update::{self, Status as UpdateStatus};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::command::CommandState;
use gpui_kit::component::menu::{DropdownMenu, PopupMenu};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, v_flex, Disableable, Icon, IndexPath, Sizable, TitleBar, WindowExt};
use gpui_kit::*;
use std::time::Duration;
use theme::*;
use widgets::*;

actions!(
    sensfinder,
    [
        Page1,
        Page2,
        Page3,
        Page4,
        Page5,
        Page6,
        Page7,
        NewSession,
        ToggleSidebar,
        Rescan,
        ExportData,
        ImportData,
        ExportReport,
        Quit,
        MeasureTurn,
        MeasureDpi,
        ThemeSystem,
        ThemeLight,
        ThemeDark,
        OpenSource,
        TogglePalette,
        CheckUpdates
    ]
);

const CONTEXT: &str = "SensFinder";

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Page {
    Dashboard,
    Test,
    Analysis,
    Games,
    Crosshair,
    History,
    Settings,
}

pub(crate) const PAGES: [Page; 7] =
    [Page::Dashboard, Page::Test, Page::Analysis, Page::Games, Page::Crosshair, Page::History, Page::Settings];

impl Page {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Page::Dashboard => tr("Tableau de bord"),
            Page::Test => tr("Nouveau test"),
            Page::Analysis => tr("Analyse"),
            Page::Games => tr("Mes jeux"),
            Page::Crosshair => tr("Viseur"),
            Page::History => tr("Historique"),
            Page::Settings => tr("Réglages"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Page::Dashboard => IconName::LayoutDashboard,
            Page::Test => IconName::Target,
            Page::Analysis => IconName::ChartLine,
            Page::Games => IconName::Gamepad2,
            Page::Crosshair => IconName::Crosshair,
            Page::History => IconName::Undo2,
            Page::Settings => IconName::Settings,
        }
    }
}

pub(crate) type Choices = Entity<SelectState<Vec<SharedString>>>;

/// Une ligne de la liste des jeux : le nom, et ce qu'on sait de ses réglages.
#[derive(Clone)]
pub(crate) struct GameChoice {
    name: SharedString,
    detail: SharedString,
}

impl SearchableListItem for GameChoice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &SharedString {
        &self.name
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut row = v_flex().w_full().py_0p5().child(self.name.clone());
        if !self.detail.is_empty() {
            row = row.child(div().text_xs().text_color(c(pal().muted)).child(self.detail.clone()));
        }
        row
    }
}

pub(crate) struct Sliders {
    pub blocks: Entity<SliderState>,
    pub flick: Entity<SliderState>,
    pub track: Entity<SliderState>,
    pub style: Entity<SliderState>,
}

pub(crate) struct SensView {
    pub core: Core,
    pub page: Page,
    /// Jeu affiché en détail dans la page « Mes jeux ».
    pub game_index: usize,
    pub sliders: Sliders,
    pub target_select: Entity<SelectState<Vec<GameChoice>>>,
    pub language_select: Choices,
    focus: FocusHandle,
    /// Présente quand la palette de commandes est ouverte.
    palette: Option<Entity<CommandState>>,
    /// Fond de l'aperçu du viseur.
    pub preview_bg: usize,
    /// Contenu actuel de la liste des jeux, pour la mettre à jour quand une valeur change.
    choices_shown: String,
    _subs: Vec<Subscription>,
}

/// Choix du jeu cible : « aucun » puis les jeux détectés, avec leur état et leur réglage actuel.
fn target_choices(core: &Core) -> (Vec<GameChoice>, usize) {
    let mut items = vec![GameChoice { name: tr("aucun").into(), detail: SharedString::default() }];
    items.extend(core.scan.games.iter().map(|g| {
        let mut detail =
            vec![if g.installed { tr("installé").to_string() } else { tr("réglages seuls, jeu absent de ce PC").to_string() }];
        // la valeur brute du jeu (visée libre), puis son équivalent quand il est connu
        let raw = g.sections.iter().find(|sec| sec.title == "Visée libre").and_then(|sec| sec.items.first());
        if let Some(v) = raw.and_then(|(_, v)| v.parse::<f64>().ok()) {
            let v = format!("{v:.3}");
            detail.push(format!("{} {}", tr("Sensibilité"), v.trim_end_matches('0').trim_end_matches('.')));
        }
        if let Some(cm) = core.game_cm(g) {
            detail.push(format!("{cm:.1} cm / 360°"));
        }
        if let Some(fov) = g.hfov {
            detail.push(format!("FOV {fov:.0}°"));
        }
        GameChoice { name: g.name.clone().into(), detail: detail.join(" · ").into() }
    }));
    let selected = items.iter().position(|n| n.name.as_ref() == core.store.settings.target_game).unwrap_or(0);
    (items, selected)
}

fn signature(items: &[GameChoice], selected: usize) -> String {
    items.iter().fold(selected.to_string(), |acc, g| acc + &g.name + &g.detail)
}

impl SensView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut core = Core::new();
        update::set_mode(core.store.settings.updates);
        if core.store.settings.updates != update::OFF {
            core.check_updates(false);
        }
        let s = core.store.settings.clone();
        apply_theme(s.theme as usize, window, cx);

        let slider = |min: f32, max: f32, step: f32, value: f32, cx: &mut Context<Self>| {
            cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value))
        };
        let sliders = Sliders {
            blocks: slider(4., 20., 1., s.n_blocks as f32, cx),
            flick: slider(8., 30., 1., s.flick_dur as f32, cx),
            track: slider(5., 20., 1., s.track_dur as f32, cx),
            style: slider(0., 100., 5., (s.w_flick * 100.0) as f32, cx),
        };
        let mut subs = Vec::new();
        let bind = |state: &Entity<SliderState>, set: fn(&mut Settings, f64), cx: &mut Context<Self>| {
            cx.subscribe(state, move |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    set(&mut this.core.store.settings, value.start() as f64);
                    this.core.changed();
                    cx.notify();
                }
            })
        };
        subs.push(bind(&sliders.blocks, |s, v| s.n_blocks = v.round() as u32, cx));
        subs.push(bind(&sliders.flick, |s, v| s.flick_dur = v.round(), cx));
        subs.push(bind(&sliders.track, |s, v| s.track_dur = v.round(), cx));
        subs.push(bind(&sliders.style, |s, v| s.w_flick = (v / 100.0).clamp(0.0, 1.0), cx));

        let (games, game_at) = target_choices(&core);
        let target_select = cx.new(|cx| SelectState::new(games, Some(IndexPath::default().row(game_at)), window, cx));
        subs.push(cx.subscribe_in(&target_select, window, |this, _, event: &SelectEvent<Vec<GameChoice>>, _, cx| {
            let SelectEvent::Confirm(Some(name)) = event else { return };
            let known = this.core.scan.games.iter().any(|g| g.name == name.as_ref());
            this.core.set_target(if known { name.as_ref() } else { "" });
            cx.notify();
        }));
        let languages: Vec<SharedString> = i18n::LANGS.iter().map(|l| l.1.into()).collect();
        let lang_at = i18n::index_of(i18n::current()).unwrap_or(0);
        let language_select = cx.new(|cx| SelectState::new(languages, Some(IndexPath::default().row(lang_at)), window, cx));
        subs.push(cx.subscribe_in(&language_select, window, |this, _, event: &SelectEvent<Vec<SharedString>>, window, cx| {
            let SelectEvent::Confirm(Some(name)) = event else { return };
            if let Some((code, _)) = i18n::LANGS.iter().find(|l| l.1 == name.as_ref()) {
                this.core.set_language(code);
                this.refresh_choices(window, cx);
                cx.notify();
            }
        }));
        // suit le passage clair / sombre de Windows
        subs.push(cx.observe_window_appearance(window, |this, window, cx| {
            apply_theme(this.core.store.settings.theme as usize, window, cx);
            cx.notify();
        }));
        // retient la place de la fenêtre
        subs.push(cx.observe_window_bounds(window, |this, window, _| {
            if let WindowBounds::Windowed(b) = window.window_bounds() {
                let bounds = [b.origin.x.into(), b.origin.y.into(), b.size.width.into(), b.size.height.into()];
                if this.core.store.settings.window != Some(bounds) {
                    this.core.store.settings.window = Some(bounds);
                    this.core.save();
                }
            }
        }));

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

        let shown = signature(&target_choices(&core).0, game_at);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // page initiale, pour les captures d'écran et les vérifications
        let page = std::env::var("SENSFINDER_TAB").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
        SensView {
            core,
            page: PAGES[page.min(PAGES.len() - 1)],
            game_index: 0,
            sliders,
            target_select,
            language_select,
            focus,
            palette: None,
            preview_bg: 0,
            choices_shown: shown,
            _subs: subs,
        }
    }

    /// Après un nouveau scan ou un changement de langue : met à jour les listes déroulantes.
    pub(crate) fn refresh_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (games, at) = target_choices(&self.core);
        self.choices_shown = signature(&games, at);
        self.target_select.update(cx, |s, cx| {
            s.set_items(games, window, cx);
            s.set_selected_index(Some(IndexPath::default().row(at)), window, cx);
        });
    }

    pub(crate) fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    /// Les réglages ont changé autrement que par les curseurs : les repositionner.
    pub(crate) fn sync_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let s = self.core.store.settings.clone();
        for (state, value) in [
            (&self.sliders.blocks, s.n_blocks as f32),
            (&self.sliders.flick, s.flick_dur as f32),
            (&self.sliders.track, s.track_dur as f32),
            (&self.sliders.style, (s.w_flick * 100.0) as f32),
        ] {
            state.update(cx, |st, cx| st.set_value(value, window, cx));
        }
    }

    /// Les messages de la logique deviennent des notifications.
    fn flush_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let messages: Vec<Notification> = [
            self.core.apply_msg.take().map(Notification::info),
            self.core.report_msg.take().map(Notification::info),
            self.core.save_error.take().map(Notification::error),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !messages.is_empty() {
            window.defer(cx, move |window, cx| {
                for m in messages {
                    window.push_notification(m, cx);
                }
            });
        }
    }

    pub(crate) fn set_theme(&mut self, choice: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.core.store.settings.theme = choice as u8;
        self.core.save();
        apply_theme(choice, window, cx);
        cx.notify();
    }

    /// Barre de titre : icône et menus. `occlude` rend les menus cliquables dans la zone de déplacement.
    fn title_bar(&self) -> impl IntoElement {
        let focus = self.focus.clone();
        let menu = |id: &'static str, label: &'static str, build: fn(PopupMenu) -> PopupMenu| {
            let focus = focus.clone();
            div().occlude().child(
                Button::new(id)
                    .label(label)
                    .ghost()
                    .small()
                    .dropdown_menu(move |m, _, _| build(m.action_context(focus.clone()).min_w(px(230.)))),
            )
        };
        TitleBar::new().child(
            h_flex()
                .w_full()
                .items_center()
                .gap_0p5()
                .child(Icon::new(IconName::Crosshair).size(px(15.)).text_color(c(pal().accent)).mr_2())
                .child(menu("menu-file", tr("Fichier"), |m| {
                    m.menu(tr("Exporter les données"), Box::new(ExportData))
                        .menu(tr("Importer les données"), Box::new(ImportData))
                        .menu(tr("Exporter le rapport (.txt)"), Box::new(ExportReport))
                        .separator()
                        .menu(tr("Quitter"), Box::new(Quit))
                }))
                .child(menu("menu-session", tr("Session"), |m| {
                    m.menu(tr("Démarrer une session"), Box::new(NewSession))
                        .separator()
                        .menu(tr("Mesurer un tour (F7)"), Box::new(MeasureTurn))
                        .menu(tr("Mesurer le DPI"), Box::new(MeasureDpi))
                        .menu(tr("Rescanner ce PC"), Box::new(Rescan))
                }))
                .child(menu("menu-view", tr("Affichage"), |m| {
                    m.menu(tr("Rechercher une commande"), Box::new(TogglePalette))
                        .separator()
                        .menu(tr("Tableau de bord"), Box::new(Page1))
                        .menu(tr("Nouveau test"), Box::new(Page2))
                        .menu(tr("Analyse"), Box::new(Page3))
                        .menu(tr("Mes jeux"), Box::new(Page4))
                        .menu(tr("Viseur"), Box::new(Page5))
                        .menu(tr("Historique"), Box::new(Page6))
                        .menu(tr("Réglages"), Box::new(Page7))
                        .separator()
                        .menu(tr("Menu réduit"), Box::new(ToggleSidebar))
                        .separator()
                        .menu(tr("Comme Windows"), Box::new(ThemeSystem))
                        .menu(tr("Clair"), Box::new(ThemeLight))
                        .menu(tr("Sombre"), Box::new(ThemeDark))
                }))
                .child(menu("menu-help", tr("Aide"), |m| {
                    m.menu(tr("Rechercher les mises à jour"), Box::new(CheckUpdates))
                        .menu(tr("Code source et signalement de problèmes"), Box::new(OpenSource))
                        .menu(tr("À propos"), Box::new(Page7))
                }))
                .child(div().flex_1())
                .child(muted("Sens Finder").pr_3()),
        )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let running = self.core.session.is_some();
        h_flex()
            .w_full()
            .h(px(42.))
            .flex_shrink_0()
            .items_center()
            .gap_1p5()
            .px_2()
            .bg(c(pal().chrome))
            .border_b_1()
            .border_color(c(pal().border))
            .child(
                Button::new("tool-start")
                    .icon(IconName::Play)
                    .label(if running { tr("Session en cours...") } else { tr("Démarrer une session") })
                    .primary()
                    .small()
                    .disabled(running)
                    .tooltip("Ctrl+N")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.start_session();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("tool-measure")
                    .icon(IconName::Ruler)
                    .label(tr("Mesurer un tour (F7)"))
                    .ghost()
                    .small()
                    .disabled(self.core.measure.is_some() || self.core.target().is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.measure_turn(cx))),
            )
            .child(
                Button::new("tool-rescan")
                    .icon(IconName::RefreshCw)
                    .label(tr("Rescanner ce PC"))
                    .ghost()
                    .small()
                    .tooltip("F5")
                    .on_click(cx.listener(|this, _, window, cx| this.rescan(window, cx))),
            )
            .child(div().flex_1())
            .child(
                h_flex()
                    .id("search")
                    .w(px(260.))
                    .h(px(26.))
                    .items_center()
                    .gap_2()
                    .px_2()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(c(pal().border))
                    .bg(c(pal().surface))
                    .cursor_pointer()
                    .hover(|s| s.border_color(c(pal().accent)))
                    .child(Icon::new(IconName::Search).size(px(13.)).text_color(c(pal().muted)))
                    .child(muted(tr("Rechercher une commande")))
                    .child(div().flex_1())
                    .child(muted("Ctrl+K"))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle_palette(window, cx))),
            )
            .child(div().flex_1())
            .child(muted(tr("Jeu cible")))
            .child(div().w(px(240.)).child(
                Select::new(&self.target_select).small().menu_width(px(360.)).menu_max_h(px(600.)).variable_item_height(true),
            ))
    }

    fn rescan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.core.rescan();
        self.refresh_choices(window, cx);
        cx.notify();
    }

    pub(crate) fn check_updates(&mut self, cx: &mut Context<Self>) {
        self.core.check_updates(true);
        cx.notify();
    }

    /// Installe la version téléchargée puis ferme ; jamais pendant un test ou une mesure.
    pub(crate) fn restart_to_update(&mut self, cx: &mut Context<Self>) {
        if self.core.session.is_some() || self.core.measure.is_some() {
            self.core.apply_msg = Some(tr("Terminez d'abord le test ou la mesure en cours.").to_string());
        } else if self.core.updater.restart() {
            cx.quit();
        }
        cx.notify();
    }

    /// Case de la barre d'état, présente seulement s'il y a quelque chose à installer.
    fn update_cell(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (text, action): (String, Option<fn(&mut Self, &mut Context<Self>)>) = match &self.core.updater.status {
            UpdateStatus::Available(r) => (
                trf("Télécharger la version {0}", std::slice::from_ref(&r.version)),
                Some(|v, cx| {
                    v.core.updater.download();
                    cx.notify();
                }),
            ),
            UpdateStatus::Downloading(version) => {
                (trf("Téléchargement de la version {0}...", std::slice::from_ref(version)), None)
            }
            UpdateStatus::Ready(s) => {
                (trf("Redémarrer pour installer la version {0}", std::slice::from_ref(&s.version)), Some(Self::restart_to_update))
            }
            _ => return None,
        };
        let mut cell = div()
            .id("update")
            .px_3()
            .h_full()
            .flex()
            .items_center()
            .border_l_1()
            .border_color(c(pal().border))
            .text_color(c(pal().accent))
            .child(text);
        if let Some(run) = action {
            cell = cell
                .cursor_pointer()
                .hover(|s| s.bg(c(pal().hover)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| run(this, cx)));
        }
        Some(cell.into_any_element())
    }

    /// Mesure un tour dans le jeu cible ; le résultat s'affiche sur le tableau de bord.
    fn measure_turn(&mut self, cx: &mut Context<Self>) {
        if self.core.target().is_some() {
            self.core.start_measure();
            self.page = Page::Dashboard;
            cx.notify();
        }
    }

    /// Navigation groupée : travail, bibliothèque, puis réglages en bas.
    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let collapsed = self.core.store.settings.sidebar_collapsed;
        let item = |p: Page, cx: &mut Context<Self>| {
            let active = self.page == p;
            let mut row = h_flex()
                .id(("nav", p as usize))
                .h(px(30.))
                .w_full()
                .items_center()
                .gap_2()
                .px_2()
                .rounded(px(4.))
                .cursor_pointer()
                .when_active(active)
                .hover(|s| s.bg(c(pal().hover)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.go(p, cx)))
                .child(div().w(px(3.)).h(px(16.)).rounded(px(2.)).bg(if active { c(pal().accent) } else { transparent_black() }))
                .child(Icon::new(p.icon()).size(px(15.)).text_color(c(if active { pal().accent } else { pal().muted })));
            if collapsed {
                row = row.tooltip(move |window, cx| Tooltip::new(p.title()).build(window, cx));
            } else {
                row = row.child(div().child(p.title()));
            }
            row
        };
        let separator = || div().w_full().h(px(1.)).my_1p5().bg(c(pal().border));
        let mut nav = v_flex()
            .w(px(if collapsed { 46. } else { 200. }))
            .h_full()
            .flex_shrink_0()
            .p_1p5()
            .gap_0p5()
            .bg(c(pal().chrome))
            .border_r_1()
            .border_color(c(pal().border));
        for p in [Page::Dashboard, Page::Test, Page::Analysis] {
            nav = nav.child(item(p, cx));
        }
        nav = nav.child(separator());
        for p in [Page::Games, Page::Crosshair, Page::History] {
            nav = nav.child(item(p, cx));
        }
        nav.child(div().flex_1()).child(item(Page::Settings, cx))
    }

    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.core.store.settings.sidebar_collapsed ^= true;
        self.core.save();
        cx.notify();
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = &self.core.store.settings;
        let mouse = self.core.mouse.name.clone().unwrap_or_else(|| tr("Souris non identifiée").into());
        let state = if self.core.measure.is_some() {
            colored(tr("Mesure F7 en cours"), pal().warn)
        } else if self.core.session.is_some() {
            colored(tr("Session en cours..."), pal().good)
        } else {
            colored(tr("Prêt"), pal().muted)
        };
        let cell = |text: String| div().px_3().border_l_1().border_color(c(pal().border)).text_color(c(pal().muted)).child(text);
        h_flex()
            .w_full()
            .h(px(24.))
            .flex_shrink_0()
            .items_center()
            .text_xs()
            .bg(c(pal().chrome))
            .border_t_1()
            .border_color(c(pal().border))
            .child(div().px_3().child(state))
            .child(div().flex_1())
            .children(self.update_cell(cx))
            .child(cell(format!("{mouse} · {:.0} DPI", s.dpi)))
            .child(cell(self.core.rec.as_ref().map_or_else(|| "- cm / 360°".into(), |r| format!("{:.1} cm / 360°", r.cm))))
            .child(cell(trf("{0} blocs mesurés", &[self.core.store.blocks.len().to_string()])))
            .child(cell(format!("v{}", env!("CARGO_PKG_VERSION"))))
    }

    fn ask_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        ask(
            cx.entity().downgrade(),
            tr("Importer").to_string(),
            tr("Les réglages, mesures et journal actuels seront remplacés par le fichier exporté.").to_string(),
            window,
            cx,
            |v| v.core.import_data(),
        );
    }
}

/// Fond de l'entrée de navigation active.
trait ActiveRow: Sized {
    fn when_active(self, active: bool) -> Self;
}

impl<T: Styled> ActiveRow for T {
    fn when_active(self, active: bool) -> Self {
        if active {
            self.bg(c(pal().hover)).font_weight(FontWeight::SEMIBOLD)
        } else {
            self
        }
    }
}

impl Render for SensView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.flush_messages(window, cx);
        let (games, at) = target_choices(&self.core);
        if signature(&games, at) != self.choices_shown {
            cx.defer_in(window, |this, window, cx| this.refresh_choices(window, cx));
        }
        let content = match self.page {
            Page::Dashboard => self.dashboard_page(cx),
            Page::Test => self.test_page(cx),
            Page::Analysis => self.analysis_page(cx),
            Page::Games => self.games_page(cx),
            Page::Crosshair => self.crosshair_page(cx),
            Page::History => self.history_page(cx),
            Page::Settings => self.settings_page(cx),
        };
        macro_rules! goto {
            ($root:ident, $($action:ident => $page:expr),*) => {
                $root $(.on_action(cx.listener(|this, _: &$action, _, cx| this.go($page, cx))))*
            };
        }
        let root = v_flex().key_context(CONTEXT).track_focus(&self.focus).size_full().relative();
        let root = goto!(root, Page1 => Page::Dashboard, Page2 => Page::Test, Page3 => Page::Analysis,
            Page4 => Page::Games, Page5 => Page::Crosshair, Page6 => Page::History, Page7 => Page::Settings);
        let page = self.page as usize;
        let content = content.into_iter().enumerate().map(|(i, block)| motion::enter(format!("block-{page}-{i}"), i, block));
        let layer = self.palette_layer(cx);
        root.on_action(cx.listener(|this, _: &TogglePalette, window, cx| this.toggle_palette(window, cx)))
            .on_action(cx.listener(|this, _: &NewSession, _, cx| {
                this.core.start_session();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &CheckUpdates, _, cx| this.check_updates(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &Rescan, window, cx| this.rescan(window, cx)))
            .on_action(cx.listener(|this, _: &MeasureTurn, _, cx| this.measure_turn(cx)))
            .on_action(cx.listener(|this, _: &MeasureDpi, _, cx| {
                this.core.start_calib();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ExportData, _, cx| {
                this.core.export_data();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ImportData, window, cx| this.ask_import(window, cx)))
            .on_action(cx.listener(|this, _: &ExportReport, _, cx| {
                this.core.export_report();
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .on_action(cx.listener(|this, _: &ThemeSystem, window, cx| this.set_theme(0, window, cx)))
            .on_action(cx.listener(|this, _: &ThemeLight, window, cx| this.set_theme(1, window, cx)))
            .on_action(cx.listener(|this, _: &ThemeDark, window, cx| this.set_theme(2, window, cx)))
            .on_action(cx.listener(|_, _: &OpenSource, _, cx| cx.open_url(env!("CARGO_PKG_REPOSITORY"))))
            .bg(c(pal().bg))
            .text_color(c(pal().text))
            .font_family("Segoe UI")
            .text_size(px(13.))
            .child(self.title_bar())
            .child(self.toolbar(cx))
            .child(
                h_flex().flex_1().min_h(px(0.)).w_full().items_start().child(self.nav(cx)).child(
                    div().flex_1().h_full().min_w(px(0.)).overflow_hidden().child(
                        v_flex().id(("page", self.page as usize)).size_full().overflow_y_scrollbar().child(
                            v_flex()
                                .w_full()
                                .max_w(px(1100.))
                                .p_4()
                                .gap_3()
                                .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(self.page.title()))
                                .children(content),
                        ),
                    ),
                ),
            )
            .child(self.status_bar(cx))
            .children(layer)
    }
}

/// Une seule fenêtre à la fois (elles écriraient le même fichier) : une seconde ouverture
/// ramène la première au premier plan.
fn already_running() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attributes: *const u8, owner: i32, name: *const u16) -> *mut u8;
        fn GetLastError() -> u32;
        fn CloseHandle(handle: *mut u8) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut u8;
        fn ShowWindow(window: *mut u8, command: i32) -> i32;
        fn IsIconic(window: *mut u8) -> i32;
        fn SetForegroundWindow(window: *mut u8) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // le nom dépend du dossier de données : un profil de test n'est pas bloqué par le vrai
    let data = crate::state::data_path().to_string_lossy().replace('\\', "/");
    let name = wide(&format!("SensFinder:{data}"));
    // SAFETY: chaînes UTF-16 terminées par zéro, vivantes pendant les appels ; le mutex est
    // volontairement gardé jusqu'à la fin du processus.
    unsafe {
        // relancé par une mise à jour : laisse à l'ancienne version le temps de se fermer
        let mut tries = if std::env::args().any(|a| a == update::RELAUNCHED) { 50 } else { 0 };
        loop {
            let mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if GetLastError() != 183 {
                return false;
            }
            if tries == 0 {
                break;
            }
            tries -= 1;
            CloseHandle(mutex);
            std::thread::sleep(Duration::from_millis(200));
        }
        let window = FindWindowW(std::ptr::null(), wide("Sens Finder").as_ptr());
        if !window.is_null() {
            if IsIconic(window) != 0 {
                ShowWindow(window, 9);
            }
            SetForegroundWindow(window);
        }
        true
    }
}

pub fn run() {
    if already_running() {
        return;
    }
    application().with_assets(assets::AllAssets).run(|cx| {
        init(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-k", TogglePalette, None),
            KeyBinding::new("ctrl-1", Page1, None),
            KeyBinding::new("ctrl-2", Page2, None),
            KeyBinding::new("ctrl-3", Page3, None),
            KeyBinding::new("ctrl-4", Page4, None),
            KeyBinding::new("ctrl-5", Page5, None),
            KeyBinding::new("ctrl-6", Page6, None),
            KeyBinding::new("ctrl-7", Page7, None),
            KeyBinding::new("ctrl-,", Page7, None),
            KeyBinding::new("ctrl-n", NewSession, None),
            KeyBinding::new("ctrl-b", ToggleSidebar, None),
            KeyBinding::new("f5", Rescan, None),
            KeyBinding::new("ctrl-q", Quit, None),
        ]);
        cx.on_app_quit(|_| {
            update::install_on_quit();
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let saved = std::fs::read_to_string(crate::state::data_path())
            .ok()
            .and_then(|t| serde_json::from_str::<crate::state::Store>(&t).ok())
            .and_then(|s| s.settings.window);
        let centered = Bounds::centered(None, size(px(1320.), px(880.)), cx);
        // une position hors des écrans actuels (moniteur débranché) est ignorée
        let bounds = saved
            .map(|[x, y, w, h]| Bounds { origin: point(px(x), px(y)), size: size(px(w), px(h)) })
            .filter(|b| cx.displays().iter().any(|d| d.bounds().contains(&b.center())))
            .unwrap_or(centered);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(1040.), px(660.))),
            ..TitleBar::window_options()
        };
        open_window(options, cx, |window, cx| {
            window.set_window_title("Sens Finder");
            cx.new(|cx| {
                let mut view = SensView::new(window, cx);
                if std::env::var_os("SENSFINDER_PALETTE").is_some() {
                    view.toggle_palette(window, cx);
                }
                view
            })
        })
        .detach_and_log_err(cx);
    });
}
