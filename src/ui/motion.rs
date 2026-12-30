//! Animations courtes, coupées si Windows a désactivé les effets d'animation.

use gpui_kit::*;
use std::sync::OnceLock;
use std::time::Duration;

/// Réglage Windows « Effets d'animation ».
pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut i32, flags: u32) -> i32;
        }
        let mut on = 1i32;
        // SAFETY: SPI_GETCLIENTAREAANIMATION écrit un BOOL dans `on`.
        let ok = unsafe { SystemParametersInfoW(0x1042, 0, &mut on, 0) };
        ok == 0 || on != 0
    })
}

fn curve(ms: u64) -> Animation {
    Animation::new(Duration::from_millis(if enabled() { ms } else { 1 })).with_easing(ease_out_quint())
}

/// Élément reconstruit à chaque image avec une avancée de 0 à 1. L'animation rejoue quand `id` change.
pub(crate) fn progress<E: IntoElement + 'static>(
    id: impl Into<SharedString>,
    ms: u64,
    build: impl Fn(f32) -> E + 'static,
) -> impl IntoElement {
    div().w_full().with_animation(ElementId::Name(id.into()), curve(ms), move |el, t| el.child(build(t)))
}

/// Fait apparaître un bloc en fondu, en le remontant de quelques pixels.
pub(crate) fn enter(id: impl Into<SharedString>, order: usize, content: impl IntoElement + 'static) -> impl IntoElement {
    let ms = 260 + 90 * order.min(4) as u64;
    div()
        .w_full()
        .relative()
        .child(content)
        .with_animation(ElementId::Name(id.into()), curve(ms), |el, t| el.opacity(t).top(px((1.0 - t) * 14.0)))
}
