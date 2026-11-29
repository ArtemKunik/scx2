//! Palette, type and egui style: the "monolith" design language.
//!
//! One stage, one light. The screen is a black field with a single centred
//! column; depth comes from hairlines and from the amp's own materials, never
//! from gradients or drop shadows on the chrome. One accent -- the amber of a
//! warm tube -- marks what needs attention (selection, unsaved edits, the
//! primary action) and nothing else.
//!
//! Type is IBM Plex Sans, shipped with the binary so the identity is identical
//! on every platform, with IBM Plex Mono for values and serials.

use eframe::egui::{
    self, style::ScrollStyle, Color32, FontData, FontDefinitions, FontFamily, FontId, Margin,
    Rounding, Stroke, Vec2,
};

/// The stage. Everything floats on it.
pub const WINDOW: Color32 = Color32::from_rgb(3, 3, 4);
/// The library rail, a shade above the stage.
pub const SIDEBAR: Color32 = Color32::from_rgb(7, 7, 9);
/// A raised surface: cards, dialogs, menus.
pub const RAISED: Color32 = Color32::from_rgb(15, 15, 18);
/// The only border width we allow on chrome.
pub const HAIRLINE: Color32 = Color32::from_rgb(31, 31, 36);
/// A second, quieter rule.
pub const HAIRLINE_SOFT: Color32 = Color32::from_rgb(21, 21, 25);
pub const TEXT: Color32 = Color32::from_rgb(246, 243, 236);
pub const TEXT_2: Color32 = Color32::from_rgb(164, 160, 152);
pub const TEXT_3: Color32 = Color32::from_rgb(106, 102, 95);
/// Lamp amber. The one accent.
pub const AMBER: Color32 = Color32::from_rgb(255, 179, 71);
pub const AMBER_INK: Color32 = Color32::from_rgb(26, 16, 2);
pub const ERROR: Color32 = Color32::from_rgb(255, 107, 94);

pub fn stroke(width: f32, color: Color32) -> Stroke {
    Stroke { width, color }
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sans".into()))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Tabular figures: values, slots, firmware strings.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono".into()))
}

/// Heavier figures, for the one number a control is showing.
pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono-medium".into()))
}

fn face(name: &'static str, bytes: &'static [u8]) -> (String, FontData) {
    (
        name.to_string(),
        FontData::from_static(bytes).tweak(egui::FontTweak {
            scale: 1.0,
            y_offset_factor: 0.0,
            y_offset: 0.0,
            baseline_offset_factor: 0.0,
        }),
    )
}

fn install_fonts(ctx: &egui::Context) {
    use FontFamily::{Monospace, Proportional};

    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&Proportional].clone();

    let (sans, sans_data) = face(
        "plex-sans",
        include_bytes!("../../assets/fonts/IBMPlexSans-Regular.ttf"),
    );
    let (medium_font, medium_data) = face(
        "plex-sans-medium",
        include_bytes!("../../assets/fonts/IBMPlexSans-Medium.ttf"),
    );
    let (semibold_font, semibold_data) = face(
        "plex-sans-semibold",
        include_bytes!("../../assets/fonts/IBMPlexSans-SemiBold.ttf"),
    );
    let (mono_font, mono_data) = face(
        "plex-mono",
        include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf"),
    );
    let (mono_medium_font, mono_medium_data) = face(
        "plex-mono-medium",
        include_bytes!("../../assets/fonts/IBMPlexMono-Medium.ttf"),
    );

    fonts.font_data.insert(sans.clone(), sans_data);
    fonts.font_data.insert(medium_font.clone(), medium_data);
    fonts.font_data.insert(semibold_font.clone(), semibold_data);
    fonts.font_data.insert(mono_font.clone(), mono_data);
    fonts.font_data.insert(mono_medium_font.clone(), mono_medium_data);

    // Every family keeps egui's own font as a fallback for glyphs Plex lacks.
    for (family, name) in [
        (Proportional, sans.clone()),
        (Monospace, mono_font.clone()),
        (FontFamily::Name("sans".into()), sans),
        (FontFamily::Name("medium".into()), medium_font),
        (FontFamily::Name("semibold".into()), semibold_font),
        (FontFamily::Name("mono".into()), mono_font),
        (FontFamily::Name("mono-medium".into()), mono_medium_font),
    ] {
        let list = fonts.families.entry(family).or_insert_with(|| fallback.clone());
        list.insert(0, name);
    }
    ctx.set_fonts(fonts);
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);

    let mut style = (*ctx.style()).clone();
    let visuals = &mut style.visuals;
    *visuals = egui::Visuals::dark();
    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = WINDOW;
    visuals.window_fill = RAISED;
    visuals.window_stroke = stroke(1.0, HAIRLINE);
    visuals.window_rounding = Rounding::same(6.0);
    visuals.menu_rounding = Rounding::same(6.0);
    visuals.extreme_bg_color = WINDOW;
    visuals.widgets.noninteractive.bg_fill = RAISED;
    visuals.widgets.noninteractive.bg_stroke = stroke(1.0, HAIRLINE);
    visuals.widgets.inactive.bg_fill = RAISED;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.hovered.bg_fill = HAIRLINE;
    visuals.widgets.hovered.weak_bg_fill = HAIRLINE;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.active.bg_fill = HAIRLINE;
    visuals.widgets.active.weak_bg_fill = HAIRLINE;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.selection.bg_fill = AMBER.gamma_multiply(0.24);
    visuals.selection.stroke = stroke(1.0, AMBER);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 18.0),
        blur: 48.0,
        spread: 0.0,
        color: Color32::from_black_alpha(180),
    };

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.menu_margin = Margin::same(6.0);
    style.spacing.scroll = ScrollStyle::floating();
    ctx.set_style(style);
}
