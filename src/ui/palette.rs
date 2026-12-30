//! Palette de commandes (Ctrl+K) : pages, actions, jeu cible, thème et langue au clavier.

use super::theme::*;
use super::{Page, SensView, PAGES};
use crate::i18n::{self, tr};
use gpui_kit::assets::IconName;
use gpui_kit::component::command::{Command, CommandGroup, CommandItem, CommandState};
use gpui_kit::component::{h_flex, v_flex, IndexPath};
use gpui_kit::*;

#[derive(Clone)]
enum Cmd {
    Go(Page),
    Start,
    Measure,
    MeasureDpi,
    Rescan,
    Copy,
    ExportData,
    ImportData,
    ExportReport,
    Sidebar,
    CheckUpdates,
    Target(String),
    Theme(usize),
    Lang(&'static str),
}

struct Entry {
    label: String,
    icon: IconName,
    hint: &'static str,
    checked: bool,
    cmd: Cmd,
}

fn entry(label: impl Into<String>, icon: IconName, hint: &'static str, cmd: Cmd) -> Entry {
    Entry { label: label.into(), icon, hint, checked: false, cmd }
}

/// Le texte en minuscules sans accents, pour qu'on trouve « Réglages » en tapant « reglages ».
fn plain(text: &str) -> SharedString {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            other => other,
        })
        .collect::<String>()
        .into()
}

impl SensView {
    /// Les commandes proposées, par groupe ; l'ordre sert aussi à retrouver l'élément choisi.
    fn commands(&self) -> Vec<(&'static str, Vec<Entry>)> {
        let s = &self.core.store.settings;
        let mut actions = Vec::new();
        if self.core.session.is_none() {
            actions.push(entry(tr("Démarrer une session"), IconName::Play, "Ctrl+N", Cmd::Start));
        }
        if self.core.target().is_some() && self.core.measure.is_none() {
            actions.push(entry(tr("Mesurer un tour (F7)"), IconName::Ruler, "", Cmd::Measure));
        }
        if self.core.rec.is_some() {
            actions.push(entry(tr("Copier la sensibilité recommandée"), IconName::Copy, "", Cmd::Copy));
        }
        actions.push(entry(tr("Mesurer le DPI"), IconName::Mouse, "", Cmd::MeasureDpi));
        actions.push(entry(tr("Rescanner ce PC"), IconName::RefreshCw, "F5", Cmd::Rescan));
        actions.push(entry(tr("Exporter les données"), IconName::Download, "", Cmd::ExportData));
        actions.push(entry(tr("Importer les données"), IconName::Upload, "", Cmd::ImportData));
        actions.push(entry(tr("Exporter le rapport (.txt)"), IconName::Download, "", Cmd::ExportReport));
        actions.push(entry(tr("Menu réduit"), IconName::PanelLeft, "Ctrl+B", Cmd::Sidebar));

        actions.push(entry(tr("Rechercher les mises à jour"), IconName::RefreshCw, "", Cmd::CheckUpdates));

        const KEYS: [&str; 7] = ["Ctrl+1", "Ctrl+2", "Ctrl+3", "Ctrl+4", "Ctrl+5", "Ctrl+6", "Ctrl+7"];
        let pages = PAGES.iter().zip(KEYS).map(|(&p, key)| entry(p.title(), p.icon(), key, Cmd::Go(p))).collect();

        let games = self
            .core
            .scan
            .games
            .iter()
            .map(|g| Entry {
                checked: g.name == s.target_game,
                ..entry(g.name.clone(), IconName::Gamepad2, "", Cmd::Target(g.name.clone()))
            })
            .collect();
        let themes = THEMES
            .iter()
            .enumerate()
            .map(|(i, t)| Entry {
                checked: s.theme as usize == i,
                ..entry(crate::i18n::tr_dyn(t), IconName::Palette, "", Cmd::Theme(i))
            })
            .collect();
        let languages = i18n::LANGS
            .iter()
            .map(|&(code, name)| Entry {
                checked: i18n::current() == code,
                ..entry(name, IconName::Languages, "", Cmd::Lang(code))
            })
            .collect();
        vec![
            (tr("Actions"), actions),
            (tr("Aller à"), pages),
            (tr("Jeu cible"), games),
            (tr("Thème"), themes),
            (tr("Langue"), languages),
        ]
    }

    pub(crate) fn toggle_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.close_palette(window, cx);
        } else {
            let state = cx.new(|cx| CommandState::new(window, cx));
            state.update(cx, |s, cx| s.focus(window, cx));
            self.palette = Some(state);
            cx.notify();
        }
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn run_command(&mut self, at: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let Some(cmd) = self.commands().get(at.section).and_then(|(_, g)| g.get(at.row)).map(|e| e.cmd.clone()) else {
            return;
        };
        self.close_palette(window, cx);
        match cmd {
            Cmd::Go(p) => self.go(p, cx),
            Cmd::Start => self.core.start_session(),
            Cmd::Measure => self.measure_turn(cx),
            Cmd::MeasureDpi => self.core.start_calib(),
            Cmd::Rescan => self.rescan(window, cx),
            Cmd::Copy => self.copy_recommendation(window, cx),
            Cmd::ExportData => self.core.export_data(),
            Cmd::ImportData => self.ask_import(window, cx),
            Cmd::ExportReport => self.core.export_report(),
            Cmd::Sidebar => self.toggle_sidebar(cx),
            Cmd::CheckUpdates => self.check_updates(cx),
            Cmd::Target(name) => {
                self.core.set_target(&name);
                self.refresh_choices(window, cx);
            }
            Cmd::Theme(i) => self.set_theme(i, window, cx),
            Cmd::Lang(code) => {
                self.core.set_language(code);
                self.refresh_choices(window, cx);
            }
        }
        cx.notify();
    }

    /// Le voile et la palette, par-dessus toute la fenêtre.
    pub(crate) fn palette_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.palette.as_ref()?;
        let view = cx.entity().downgrade();
        let confirm = view.clone();
        let mut command = Command::new(state)
            .placeholder(tr("Tapez une commande, un jeu, une page..."))
            .max_h(px(420.))
            .on_confirm(move |at, window, cx| {
                let _ = confirm.update(cx, |v, cx| v.run_command(at, window, cx));
            })
            .on_cancel(move |window, cx| {
                let _ = view.update(cx, |v, cx| v.close_palette(window, cx));
            })
            .empty(|_, _, _| div().p_4().text_color(c(pal().muted)).child(tr("Aucun résultat.")));
        for (heading, entries) in self.commands() {
            let mut group = CommandGroup::new().label(heading);
            for e in entries {
                let (label, icon, hint, checked) = (SharedString::from(e.label), e.icon, e.hint, e.checked);
                group = group.item(
                    CommandItem::new()
                        .label(label.clone())
                        .keywords([plain(&label), label.clone(), heading.into(), plain(heading)])
                        .child(move |_, _| {
                            let right = if checked { "✓" } else { hint };
                            h_flex()
                                .w_full()
                                .items_center()
                                .gap_2()
                                .child(gpui_kit::component::Icon::new(icon).size(px(15.)).text_color(c(pal().muted)))
                                .child(label.clone())
                                .child(div().flex_1())
                                .child(
                                    div().text_xs().text_color(c(if checked { pal().accent } else { pal().muted })).child(right),
                                )
                        }),
                );
            }
            command = command.group(group);
        }
        let panel = v_flex()
            .id("palette")
            .occlude()
            .w(px(580.))
            .rounded(px(10.))
            .border_1()
            .border_color(c(pal().border))
            .bg(c(pal().surface))
            .shadow_lg()
            .overflow_hidden()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(command);
        Some(
            div()
                .id("palette-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .justify_center()
                .items_start()
                .pt(px(90.))
                .bg(gpui_kit::black().opacity(0.45))
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_palette(window, cx)))
                .child(div().child(super::motion::enter("palette-in", 0, panel)).w(px(580.)))
                .into_any_element(),
        )
    }
}
