//! Texte dessiné par Windows (GDI) puis affiché comme image dans l'écran de test : le moteur
//! d'affichage du test ne sait pas composer l'arabe, le hindi ni le chinois.

use crate::i18n;
use eframe::egui::{self, Align2, Color32, Pos2};
use std::collections::HashMap;
use std::ffi::c_void;

/// Textes déjà rendus, réutilisés d'une image à l'autre.
#[derive(Default)]
pub struct Texts {
    cache: HashMap<(String, i32), egui::TextureHandle>,
}

impl Texts {
    pub fn draw(&mut self, painter: &egui::Painter, pos: Pos2, anchor: Align2, text: &str, size: f32, color: Color32) {
        let ppp = painter.ctx().pixels_per_point();
        let px = (size * ppp * 1.15).round() as i32;
        if self.cache.len() > 200 {
            self.cache.clear();
        }
        let key = (text.to_string(), px);
        if !self.cache.contains_key(&key) {
            let Some((w, h, rgba)) = render(text, px, i18n::is_rtl()) else { return };
            let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            self.cache.insert(key.clone(), painter.ctx().load_texture(text, image, egui::TextureOptions::LINEAR));
        }
        let texture = &self.cache[&key];
        let rect = anchor.anchor_size(pos, texture.size_vec2() / ppp);
        let uv = egui::Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0));
        painter.image(texture.id(), rect, uv, color);
    }
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    clr_used: u32,
    clr_important: u32,
}

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

type Handle = *mut c_void;

#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn CreateDIBSection(
        dc: Handle,
        info: *const BitmapInfoHeader,
        usage: u32,
        bits: *mut *mut u8,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn SetTextColor(dc: Handle, color: u32) -> u32;
    fn SetBkMode(dc: Handle, mode: i32) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
}

#[link(name = "user32")]
extern "system" {
    fn DrawTextW(dc: Handle, text: *const u16, len: i32, rect: *mut Rect, format: u32) -> i32;
}

const DT_CALCRECT: u32 = 0x400;
const DT_NOPREFIX: u32 = 0x800;
const DT_RTLREADING: u32 = 0x20000;

/// Rend `text` en blanc avec transparence : (largeur, hauteur, pixels RGBA non prémultipliés).
pub fn render(text: &str, px: i32, rtl: bool) -> Option<(usize, usize, Vec<u8>)> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() || px <= 0 {
        return None;
    }
    let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    let format = DT_NOPREFIX | if rtl { DT_RTLREADING } else { 0 };
    // SAFETY: séquence GDI classique sur un contexte mémoire créé et détruit ici ; `bits`
    // pointe sur w*h*4 octets alloués par CreateDIBSection et lus avant la destruction.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let font = CreateFontW(-px, 0, 0, 0, 500, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let old_font = SelectObject(dc, font);
        let mut r = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut r, format | DT_CALCRECT);
        let (w, h) = (r.right + 4, r.bottom.max(px) + 2);
        let header = BitmapInfoHeader {
            size: 40,
            width: w,
            height: -h,
            planes: 1,
            bit_count: 32,
            compression: 0,
            size_image: 0,
            x_ppm: 0,
            y_ppm: 0,
            clr_used: 0,
            clr_important: 0,
        };
        let mut bits: *mut u8 = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &header, 0, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !bitmap.is_null() && !bits.is_null() {
            let old_bitmap = SelectObject(dc, bitmap);
            SetBkMode(dc, 1);
            SetTextColor(dc, 0x00FF_FFFF);
            let mut draw = Rect { left: 2, top: 1, right: w, bottom: h };
            DrawTextW(dc, wide.as_ptr(), wide.len() as i32, &mut draw, format);
            let src = std::slice::from_raw_parts(bits, (w * h * 4) as usize);
            let rgba = src.as_chunks::<4>().0.iter().flat_map(|p| [255, 255, 255, p[1]]).collect();
            out = Some((w as usize, h as usize, rgba));
            SelectObject(dc, old_bitmap);
            DeleteObject(bitmap);
        }
        SelectObject(dc, old_font);
        DeleteObject(font);
        DeleteDC(dc);
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn renders_every_script() {
        for (text, rtl) in [("Pause", false), ("暂停", false), ("रोकें", false), ("إيقاف مؤقت", true)] {
            let (w, h, px) = super::render(text, 32, rtl).expect("rendu");
            assert!(w > 20 && h >= 32, "{text} : {w}x{h}");
            assert!(px.chunks(4).filter(|p| p[3] > 128).count() > 30, "{text} : image vide");
        }
    }
}
