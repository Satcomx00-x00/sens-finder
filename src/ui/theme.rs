//! Couleurs (clair et sombre), typographie et report sur les composants.

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use std::sync::atomic::{AtomicBool, Ordering};

pub(crate) struct Palette {
    /// Fond de la fenêtre.
    pub bg: u32,
    /// Barres : titre, outils, navigation, état.
    pub chrome: u32,
    /// Panneaux et champs.
    pub surface: u32,
    /// Fonds en retrait : en-têtes de tableau, pistes, aperçus de tracés.
    pub sunken: u32,
    pub hover: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub primary: u32,
    pub primary_hover: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    /// Blocs mesurés sur les graphiques.
    pub point: u32,
    /// Courbe « premier mouvement », distincte des corrections.
    pub ballistic: u32,
}

const LIGHT: Palette = Palette {
    bg: 0xF3F3F3,
    chrome: 0xEBEBEB,
    surface: 0xFFFFFF,
    sunken: 0xF6F6F6,
    hover: 0xE2E2E2,
    border: 0xD6D6D6,
    text: 0x1B1B1B,
    muted: 0x5F5F5F,
    accent: 0x0A66C2,
    primary: 0x0A66C2,
    primary_hover: 0x095AAB,
    good: 0x0F7B3F,
    warn: 0x8A5A00,
    bad: 0xB3261E,
    point: 0xD9620B,
    ballistic: 0x0A66C2,
};

const DARK: Palette = Palette {
    bg: 0x1F1F1F,
    chrome: 0x181818,
    surface: 0x282828,
    sunken: 0x222222,
    hover: 0x333333,
    border: 0x3A3A3A,
    text: 0xF0F0F0,
    muted: 0xA6A6A6,
    accent: 0x4DA3F0,
    primary: 0x1A6FC4,
    primary_hover: 0x2380DC,
    good: 0x5CCB86,
    warn: 0xF0B45A,
    bad: 0xF28B82,
    point: 0xF59A4A,
    ballistic: 0x4DA3F0,
};

static IS_DARK: AtomicBool = AtomicBool::new(false);

pub(crate) fn pal() -> &'static Palette {
    if IS_DARK.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

/// Choix proposés ; l'indice est la valeur enregistrée.
pub(crate) const THEMES: [&str; 3] = ["Comme Windows", "Clair", "Sombre"];

/// Police à chiffres réguliers (livrée avec Windows), pour les valeurs mesurées.
pub(crate) const NUMERIC: &str = "Bahnschrift";

pub(crate) fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// Applique le thème choisi (`choice` suit `THEMES`) et reporte ses couleurs sur les composants.
pub(crate) fn apply_theme(choice: usize, window: &Window, cx: &mut App) {
    let dark = match choice {
        1 => false,
        2 => true,
        _ => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
    };
    IS_DARK.store(dark, Ordering::Relaxed);
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    // `update` propage les couleurs modifiées aux jetons que lisent les composants
    Theme::update(cx, |theme| {
        let p = pal();
        theme.font_family = "Segoe UI".into();
        theme.font_size = px(13.);
        theme.radius = px(4.);
        theme.radius_lg = px(6.);
        theme.shadow = false;
        theme.background = c(p.surface);
        theme.foreground = c(p.text);
        theme.muted = c(p.sunken);
        theme.muted_foreground = c(p.muted);
        theme.border = c(p.border);
        theme.input = c(p.border);
        theme.ring = c(p.accent);
        theme.popover = c(p.surface);
        theme.popover_foreground = c(p.text);
        theme.secondary = c(p.surface);
        theme.secondary_hover = c(p.hover);
        theme.accent = c(p.hover);
        theme.accent_foreground = c(p.text);
        theme.primary = c(p.primary);
        theme.primary_hover = c(p.primary_hover);
        theme.primary_active = c(p.primary);
        theme.primary_foreground = c(0xFFFFFF);
        theme.button_primary = c(p.primary);
        theme.button_primary_hover = c(p.primary_hover);
        theme.button_primary_active = c(p.primary);
        theme.button_primary_foreground = c(0xFFFFFF);
        theme.slider_bar = c(p.accent);
        theme.slider_thumb = c(0xFFFFFF);
        theme.title_bar = c(p.chrome);
        theme.title_bar_border = c(p.border);
    });
}
