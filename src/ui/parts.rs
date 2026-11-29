//! The soft light falloff used for shadows and bloom.

use eframe::egui::{Color32, ColorImage};

use super::texture::to_u8;

/// White radial falloff: tint black for a shadow, or use a zero-alpha tint for
/// additive light.
pub fn glow(size: usize) -> ColorImage {
    let half = size as f32 / 2.0;
    let pixels = (0..size * size)
        .map(|i| {
            let dx = ((i % size) as f32 + 0.5 - half) / half;
            let dy = ((i / size) as f32 + 0.5 - half) / half;
            let falloff = (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0);
            let a = to_u8(falloff * falloff * (3.0 - 2.0 * falloff));
            Color32::from_rgba_premultiplied(a, a, a, a)
        })
        .collect();
    ColorImage {
        size: [size, size],
        pixels,
    }
}
