//! Painting helpers and the small hardware: screws, cloth, letter-spaced ink.

use std::sync::Arc;

use eframe::egui::{
    epaint::{Galley, RectShape},
    text::{LayoutJob, TextFormat, TextWrapping},
    Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, Vec2,
};

use super::ampstyle::Look;
use super::art::Art;
use super::theme::*;

pub(super) fn screw(painter: &Painter, center: Pos2) {
    painter.circle_filled(
        center + Vec2::new(0.0, 0.75),
        3.75,
        Color32::from_black_alpha(160),
    );
    painter.circle_filled(center, 3.25, Color32::from_rgb(112, 110, 106));
    painter.circle_filled(
        center - Vec2::new(0.5, 0.75),
        2.25,
        Color32::from_rgb(146, 144, 139),
    );
    let slot = Vec2::new(2.2, -1.2);
    painter.line_segment(
        [center - slot, center + slot],
        stroke(1.0, Color32::from_rgb(40, 39, 38)),
    );
}

/// Paint the grille cloth and its model plate, returning the plate's rectangle
/// so the caller can make it a control.
pub(super) fn paint_grille(
    painter: &Painter,
    art: &Art,
    look: &Look,
    grille: Rect,
    model_name: &str,
) -> Rect {
    let surface = art.surface(look.era);
    painter.rect_filled(grille, 4.0, Color32::from_rgb(7, 7, 7));
    tile(
        painter,
        grille,
        4.0,
        &surface.grille,
        art.ppp,
        Color32::from_gray(212),
    );
    painter.rect_stroke(grille, 4.0, stroke(1.0, Color32::from_white_alpha(18)));

    // One speaker, dead centre, felt rather than seen.
    let cloth = painter.with_clip_rect(painter.clip_rect().intersect(grille));
    let radius = (grille.height() * 0.62).min(grille.width() * 0.17);
    let center = grille.center() + Vec2::new(0.0, 4.0);
    cloth.circle_stroke(center, radius, stroke(1.0, Color32::from_black_alpha(34)));
    cloth.circle_stroke(
        center,
        radius * 0.88,
        stroke(1.0, Color32::from_black_alpha(20)),
    );
    cloth.circle_filled(center, radius * 0.30, Color32::from_black_alpha(24));
    cloth.image(
        art.glow.id(),
        Rect::from_center_size(center, Vec2::splat(radius * 2.8)),
        full_uv(),
        Color32::from_black_alpha(34),
    );

    // The model, silkscreened on the cloth at the top centre.
    let on_silver = matches!(
        look.cloth,
        super::ampstyle::Cloth::Silver | super::ampstyle::Cloth::Wheat
    );
    let cloth_ink = if on_silver {
        Color32::from_rgb(58, 54, 49)
    } else {
        Color32::from_rgb(224, 216, 200)
    };
    spaced(
        &cloth,
        Pos2::new(grille.center().x, grille.top() + 18.0),
        Align2::CENTER_TOP,
        "SUPER CHAMP X2",
        medium(8.5),
        cloth_ink.gamma_multiply(0.75),
        3.4,
    );

    // A dark engraved plate, centred on the cloth. It names the voice and is
    // the way to change it.
    let plate = Rect::from_center_size(
        Pos2::new(grille.center().x, grille.bottom() - 36.0),
        Vec2::new(320.0, 48.0),
    );
    cloth.rect_filled(
        plate.translate(Vec2::new(0.0, 2.0)).expand(1.0),
        3.0,
        Color32::from_black_alpha(120),
    );
    cloth.rect_filled(plate, 3.0, Color32::from_rgb(11, 11, 13));
    cloth.rect_stroke(plate, 3.0, stroke(1.0, Color32::from_white_alpha(26)));
    spaced(
        &cloth,
        Pos2::new(plate.center().x, plate.top() + 9.0),
        Align2::CENTER_TOP,
        &model_name.to_uppercase(),
        semibold(12.0),
        TEXT,
        2.2,
    );
    spaced(
        &cloth,
        Pos2::new(plate.center().x, plate.bottom() - 9.0),
        Align2::CENTER_BOTTOM,
        &look.tag().to_uppercase(),
        regular(8.0),
        TEXT_3,
        1.2,
    );
    plate
}

/// Dim the stage behind a modal window.
///
/// This is painted into the background layer, after the panels, so the dialog
/// windows — which live in the middle layer — stay at full brightness. One
/// object in the light, everything else recedes.
pub(super) fn shade(ctx: &eframe::egui::Context, id: &str) {
    let painter = ctx.layer_painter(eframe::egui::LayerId::new(
        eframe::egui::Order::Background,
        eframe::egui::Id::new(id),
    ));
    painter.rect_filled(ctx.screen_rect(), 0.0, Color32::from_black_alpha(150));
}

pub(super) fn full_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0))
}

/// Fill a rounded rectangle with a repeating texture at 1:1 physical pixels.
pub(super) fn tile(
    painter: &Painter,
    rect: Rect,
    rounding: f32,
    texture: &TextureHandle,
    ppp: f32,
    tint: Color32,
) {
    let [tex_w, tex_h] = texture.size();
    let mut shape = RectShape::filled(rect, rounding, tint);
    shape.fill_texture_id = texture.id();
    shape.uv = Rect::from_min_size(
        Pos2::ZERO,
        Vec2::new(
            rect.width() * ppp / tex_w as f32,
            rect.height() * ppp / tex_h as f32,
        ),
    );
    painter.add(shape);
}

pub(super) fn vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    painter.add(Shape::mesh(mesh));
}

/// Letter-spaced text, for silk-screened caps.
pub(super) fn spaced(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    spacing: f32,
) {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
}

/// Letter-spaced italic, for the amplifier's script wordmark.
pub(super) fn spaced_italic(
    painter: &Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    spacing: f32,
) {
    let mut job = LayoutJob::default();
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            italics: true,
            ..Default::default()
        },
    );
    let galley = painter.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    painter.galley(rect.min, galley, color);
}

/// One line of text ending in an ellipsis when it does not fit.
pub(super) fn elided(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}
