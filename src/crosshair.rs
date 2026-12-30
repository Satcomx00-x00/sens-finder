//! Viseur personnalisable et son code de partage.

use serde::{Deserialize, Serialize};

pub const STYLES: [&str; 4] = ["Croix", "Point", "Cercle", "Croix et point"];
pub const COLORS: [u32; 8] = [0x78FFAA, 0xFFFFFF, 0x00E5FF, 0xFFEB3B, 0xFF4D6D, 0xD16BFF, 0xFF9F43, 0x111111];

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Crosshair {
    pub style: u8,
    pub color: u32,
    /// Longueur des branches ou rayon du cercle, en points d'écran.
    pub length: u8,
    pub thickness: u8,
    pub gap: u8,
    pub dot: u8,
    pub outline: bool,
}

impl Default for Crosshair {
    fn default() -> Self {
        Crosshair { style: 0, color: COLORS[0], length: 6, thickness: 2, gap: 3, dot: 2, outline: true }
    }
}

impl Crosshair {
    /// Ramène chaque valeur dans ses bornes (données venues d'un fichier ou d'un code collé).
    pub fn clamped(mut self) -> Self {
        self.style = self.style.min(STYLES.len() as u8 - 1);
        self.color &= 0xFF_FFFF;
        self.length = self.length.clamp(1, 40);
        self.thickness = self.thickness.clamp(1, 10);
        self.gap = self.gap.min(30);
        self.dot = self.dot.clamp(1, 10);
        self
    }

    pub fn code(&self) -> String {
        format!(
            "SF1-{}-{:06X}-{}-{}-{}-{}-{}",
            self.style, self.color, self.length, self.thickness, self.gap, self.dot, self.outline as u8
        )
    }

    pub fn parse(code: &str) -> Option<Self> {
        let p: Vec<&str> = code.trim().split('-').collect();
        if p.len() != 8 || p[0] != "SF1" {
            return None;
        }
        let n = |s: &str| s.parse::<u8>().ok();
        Some(
            Crosshair {
                style: n(p[1])?,
                color: u32::from_str_radix(p[2], 16).ok()?,
                length: n(p[3])?,
                thickness: n(p[4])?,
                gap: n(p[5])?,
                dot: n(p[6])?,
                outline: n(p[7])? != 0,
            }
            .clamped(),
        )
    }

    /// Branches (x0, y0, x1, y1) relatives au centre.
    pub fn arms(&self) -> Vec<[f32; 4]> {
        if self.style != 0 && self.style != 3 {
            return Vec::new();
        }
        let (a, b) = (self.gap as f32, (self.gap + self.length) as f32);
        vec![[a, 0.0, b, 0.0], [-a, 0.0, -b, 0.0], [0.0, a, 0.0, b], [0.0, -a, 0.0, -b]]
    }

    pub fn has_dot(&self) -> bool {
        self.style == 1 || self.style == 3
    }

    pub fn circle_radius(&self) -> Option<f32> {
        (self.style == 2).then_some(self.length as f32 + self.gap as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_code_round_trip() {
        let c = Crosshair { style: 3, color: 0x00E5FF, length: 12, thickness: 3, gap: 0, dot: 4, outline: false };
        assert_eq!(Crosshair::parse(&c.code()), Some(c));
        assert_eq!(Crosshair::parse("SF1-9-FFFFFF-200-0-99-0-1").map(|c| (c.style, c.length, c.thickness)), Some((3, 40, 1)));
        assert_eq!(Crosshair::parse("n'importe quoi"), None);
    }
}
