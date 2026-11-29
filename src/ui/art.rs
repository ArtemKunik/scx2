//! Materials for the amplifier, rendered once per pixel density and era.
//!
//! Everything is computed instead of shipped as image assets, so the binary
//! needs no artwork and every texture lands 1:1 on physical pixels.

use eframe::egui::{Context, TextureHandle, TextureOptions};

use super::ampstyle::{Era, ERAS};
use super::{parts, texture};

pub struct Surface {
    pub tolex: TextureHandle,
    pub panel: TextureHandle,
    pub grille: TextureHandle,
}

pub struct Art {
    pub ppp: f32,
    surfaces: Vec<Surface>,
    /// White radial falloff: tint black for a shadow, or use a zero-alpha tint
    /// for additive light.
    pub glow: TextureHandle,
}

impl Art {
    pub fn new(ctx: &Context, ppp: f32) -> Self {
        let tile = TextureOptions::LINEAR_REPEAT;
        let once = TextureOptions::LINEAR;
        let surfaces = ERAS
            .iter()
            .map(|era| {
                let look = era.look();
                let name = era.label();
                Surface {
                    tolex: ctx.load_texture(
                        format!("tolex-{name}"),
                        texture::tolex(ppp, look.tolex, look.weave),
                        tile,
                    ),
                    panel: ctx.load_texture(
                        format!("panel-{name}"),
                        texture::panel(look.panel),
                        tile,
                    ),
                    grille: ctx.load_texture(
                        format!("grille-{name}"),
                        texture::grille(ppp, look.cloth),
                        tile,
                    ),
                }
            })
            .collect();
        Art {
            ppp,
            surfaces,
            glow: ctx.load_texture("glow", parts::glow(128), once),
        }
    }

    pub fn surface(&self, era: Era) -> &Surface {
        &self.surfaces[era.index()]
    }
}
