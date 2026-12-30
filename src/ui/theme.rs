//! Couleurs, thèmes et leur report sur les composants.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Couleurs d'un thème.
pub(crate) struct Palette {
    pub name: &'static str,
    pub accent: u32,
    pub primary: u32,
    pub primary_hover: u32,
    pub bg: u32,
    pub panel: u32,
    pub card: u32,
    pub raised: u32,
    pub border: u32,
}

macro_rules! palette {
    ($n:literal, $a:literal, $p:literal, $ph:literal, $bg:literal, $panel:literal, $card:literal, $raised:literal, $b:literal) => {
        Palette {
            name: $n,
            accent: $a,
            primary: $p,
            primary_hover: $ph,
            bg: $bg,
            panel: $panel,
            card: $card,
            raised: $raised,
            border: $b,
        }
    };
}

pub(crate) const PALETTES: [Palette; 4] = [
    palette!("Nuit", 0x6EAAFF, 0x2E68C4, 0x3A78D6, 0x0C0F16, 0x10141D, 0x161B26, 0x1E2432, 0x262E3F),
    palette!("Aurore", 0x5EE6C5, 0x1C8C75, 0x23A58A, 0x0A1110, 0x0E1716, 0x131F1D, 0x1A2A27, 0x233A35),
    palette!("Braise", 0xFF9A62, 0xC4562A, 0xD96635, 0x120E0C, 0x181210, 0x201815, 0x2B201C, 0x3D2C26),
    palette!("Orchidée", 0xC79BFF, 0x7446C4, 0x8656DA, 0x0F0D16, 0x14121D, 0x1B1827, 0x252135, 0x332E4A),
];

static THEME: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn pal() -> &'static Palette {
    &PALETTES[THEME.load(Ordering::Relaxed) % PALETTES.len()]
}

/// Courbe « premier mouvement », distincte des corrections quel que soit le thème.
pub(crate) const BALLISTIC: u32 = 0x58B7FF;
pub(crate) const MUTED: u32 = 0x8B95AB;
pub(crate) const TEXT: u32 = 0xE3E8F2;
pub(crate) const GOOD: u32 = 0x5CDC82;
pub(crate) const WARN: u32 = 0xFFD166;
pub(crate) const BAD: u32 = 0xFF826E;
pub(crate) const ORANGE: u32 = 0xFFAA5A;
pub(crate) const WHITE: u32 = 0xFFFFFF;

pub(crate) fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Choisit le thème et reporte ses couleurs sur les composants de GPUI Kit.
pub(crate) fn apply_theme(index: usize, cx: &mut App) {
    THEME.store(index, Ordering::Relaxed);
    Theme::change(ThemeMode::Dark, None, cx);
    // `update` propage les couleurs modifiées aux jetons que lisent les composants
    Theme::update(cx, |theme| {
        let p = pal();
        theme.background = c(p.bg);
        theme.foreground = c(TEXT);
        theme.muted_foreground = c(MUTED);
        theme.border = c(p.border);
        theme.input = c(p.border);
        theme.ring = c(p.accent);
        theme.popover = c(p.card);
        theme.popover_foreground = c(TEXT);
        theme.secondary = c(p.raised);
        theme.accent = c(p.raised);
        theme.accent_foreground = c(TEXT);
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
        theme.switch = c(p.border);
        theme.sidebar = c(p.panel);
        theme.sidebar_foreground = c(TEXT);
        theme.sidebar_border = c(p.border);
        theme.sidebar_accent = c(p.raised);
        theme.sidebar_accent_foreground = c(TEXT);
        theme.title_bar = c(p.panel);
        theme.title_bar_border = c(p.border);
    });
}
