//! The dial: one control, drawn as a hairline instrument rather than a
//! photograph of a knob.
//!
//! A thin track shows the sweep, a thin arc shows where the value sits, and a
//! single line is the pointer. There are no numerals around the rim; the value
//! is set once, in tabular type, under the dial.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2,
};

use super::app::Knob;
use super::knobs::MAX_KNOBS;
use super::paint::spaced;
use super::theme::*;
use crate::protocol::Kind;
use crate::{models, params};

pub(super) const DIAL_R: f32 = 42.0;

/// Knob sweep, in radians clockwise from the +x axis.
const SWEEP_START: f32 = 135.0 * std::f32::consts::PI / 180.0;

const SWEEP_END: f32 = 405.0 * std::f32::consts::PI / 180.0;

const FACE_R: f32 = 31.0;

const TRACK_R: f32 = 38.0;

/// True while the catalogue still has a knob that is not on the panel.
pub(super) fn can_add(knobs: &[Knob]) -> bool {
    knobs.len() < MAX_KNOBS
        && params::KNOBS
            .iter()
            .any(|spec| knobs.iter().all(|knob| knob.offset != spec.offset))
}

/// A knob's value, what the amp last reported, and whether it may be turned.
pub(super) struct Setting<'a> {
    pub(super) value: &'a mut u8,
    pub(super) baseline: u8,
    pub(super) editable: bool,
    /// Changes when the panel is replaced wholesale, which snaps the pointer
    /// instead of sweeping it from the previous preset's value.
    pub(super) epoch: u64,
    /// Keeps the same parameter's dials apart when it is drawn on two
    /// surfaces, such as the amp panel and the noise gate strip.
    pub(super) group: &'static str,
}

pub(super) fn knob_widget(
    ui: &mut Ui,
    painter: &Painter,
    slot: Rect,
    knob: &Knob,
    setting: Setting<'_>,
) -> egui::Response {
    let Setting {
        value,
        baseline,
        editable,
        epoch,
        group,
    } = setting;
    let center = slot.center_top() + Vec2::new(0.0, 22.0 + DIAL_R);
    let id = Id::new((group, knob.offset, epoch));
    let voice = (44..=46).contains(&knob.offset);
    let gate_threshold = params::is_gate_threshold(knob.offset);
    let range = if voice {
        13.0
    } else if gate_threshold {
        params::GATE_THRESHOLD_MAX as f32
    } else {
        255.0
    };

    let hit = Rect::from_min_max(
        center - Vec2::new(DIAL_R * 1.05, DIAL_R * 1.05),
        center + Vec2::new(DIAL_R * 1.05, DIAL_R + 24.0),
    );
    let response = ui.interact(
        hit,
        id,
        if editable {
            Sense::click_and_drag()
        } else {
            Sense::click()
        },
    );
    drag_value(ui, &response, value, range, range / 170.0);

    let target = (*value as f32 / range).clamp(0.0, 1.0);
    let eased = ui
        .ctx()
        .animate_value_with_time(id.with("sweep"), target, 0.18);
    let t = if response.dragged() { target } else { eased };
    let edited = *value != baseline;
    let active = response.hovered() || response.dragged();
    let live = edited || response.dragged();

    spaced(
        painter,
        slot.center_top() + Vec2::new(0.0, 2.0),
        Align2::CENTER_TOP,
        &knob.label.to_uppercase(),
        medium(10.0),
        if active { TEXT } else { TEXT_2 },
        2.2,
    );

    // The track: the full sweep, as a hairline that never competes.
    let track = Color32::from_white_alpha(20);
    arc(painter, center, TRACK_R, SWEEP_START, SWEEP_END, stroke(1.0, track));

    // Ticks, outside the track. Eleven marks, like a real scale; the discrete
    // gate threshold gets one per value.
    let ticks = if gate_threshold { 10 } else { 11 };
    for tick in 0..ticks {
        let t = tick as f32 / (ticks - 1) as f32;
        let angle = SWEEP_START + (SWEEP_END - SWEEP_START) * t;
        let dir = Vec2::new(angle.cos(), angle.sin());
        painter.line_segment(
            [
                center + dir * (TRACK_R + 4.0),
                center + dir * (TRACK_R + 7.0),
            ],
            stroke(1.0, Color32::from_white_alpha(if active { 46 } else { 30 })),
        );
    }

    // The face, flat and quiet.
    painter.circle_filled(center, FACE_R, Color32::from_rgb(13, 13, 15));
    painter.circle_stroke(
        center,
        FACE_R,
        stroke(1.0, if active { HAIRLINE } else { Color32::from_white_alpha(14) }),
    );

    // The value arc and the pointer.
    let angle = SWEEP_START + (SWEEP_END - SWEEP_START) * t;
    let arc_ink = if live {
        AMBER
    } else {
        Color32::from_white_alpha(150)
    };
    arc(painter, center, TRACK_R, SWEEP_START, angle, stroke(2.0, arc_ink));
    let dir = Vec2::new(angle.cos(), angle.sin());
    painter.line_segment(
        [center + dir * (FACE_R * 0.42), center + dir * (FACE_R - 1.0)],
        stroke(2.0, if live { AMBER } else { TEXT }),
    );
    painter.circle_filled(center, 1.6, if live { AMBER } else { TEXT_2 });

    if active {
        painter.circle_stroke(center, TRACK_R + 2.0, stroke(1.0, AMBER.gamma_multiply(0.35)));
    }

    let readout = if voice {
        models::model_name(Kind::Amp, models::voice_model_id(*value))
            .unwrap_or("Unknown")
            .to_string()
    } else if gate_threshold {
        format!("{}", (*value).min(params::GATE_THRESHOLD_MAX))
    } else {
        scale10(*value)
    };
    let readout_font = if voice {
        medium(11.0)
    } else {
        mono_medium(14.0)
    };
    painter.text(
        center + Vec2::new(0.0, FACE_R + 10.0),
        Align2::CENTER_TOP,
        &readout,
        readout_font,
        if edited {
            AMBER
        } else if active {
            TEXT
        } else {
            TEXT_2
        },
    );

    let hint = params::knob_spec(knob.offset)
        .map(|spec| format!("{}\n", spec.hint))
        .unwrap_or_default();
    let (cursor, how) = if editable && voice {
        (
            CursorIcon::PointingHand,
            "Click to choose an amp voice and speaker. Drag to sweep. Hold Shift for fine control.",
        )
    } else if editable {
        (
            CursorIcon::ResizeVertical,
            "Drag to adjust. Hold Shift for fine control.",
        )
    } else {
        (
            CursorIcon::Default,
            "Stored on the amp. Load the preset to turn this knob.",
        )
    };
    let value_text = if voice {
        readout.clone()
    } else if gate_threshold {
        format!(
            "{} / {}",
            (*value).min(params::GATE_THRESHOLD_MAX),
            params::GATE_THRESHOLD_MAX
        )
    } else {
        format!("{} / 10", scale10(*value))
    };
    response
        .on_hover_cursor(cursor)
        .on_hover_text(format!("{}: {value_text}\n{hint}{how}", knob.label))
}

fn arc(painter: &Painter, center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) {
    let span = (to - from).abs();
    let steps = ((span / std::f32::consts::TAU) * 96.0).ceil().max(2.0) as usize;
    let points: Vec<Pos2> = (0..=steps)
        .map(|step| {
            let angle = from + (to - from) * step as f32 / steps as f32;
            center + Vec2::new(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(points, stroke));
}

/// A raw 0..255 parameter as the 0..10 scale shown on every knob and cell.
///
/// The amp still receives the full byte; this is display only.
pub(super) fn scale10(value: u8) -> String {
    format!("{:.1}", value as f32 / 255.0 * 10.0)
}

/// Apply a drag. The value is tracked as a float while dragging: small moves
/// would otherwise round away, which froze knobs with few positions.
pub(super) fn drag_value(
    ui: &Ui,
    response: &egui::Response,
    value: &mut u8,
    range: f32,
    per_pixel: f32,
) {
    let key = response.id.with("drag-position");
    if response.drag_started() {
        ui.data_mut(|data| data.insert_temp(key, *value as f32));
    }
    if response.dragged() {
        let delta = response.drag_delta();
        let fine = if ui.input(|i| i.modifiers.shift) {
            0.2
        } else {
            1.0
        };
        let position = ui
            .data(|data| data.get_temp::<f32>(key))
            .unwrap_or(*value as f32);
        let next = (position + (delta.x - delta.y) * per_pixel * fine).clamp(0.0, range);
        ui.data_mut(|data| data.insert_temp(key, next));
        *value = next.round() as u8;
    }
    // The wheel is a second, equally direct way to turn a control. A notch is
    // about a twentieth of the range; Shift makes it finer. The wheel event is
    // consumed so the page behind a knob does not scroll at the same time.
    if response.hovered() && !response.dragged() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.01 {
            let fine = if ui.input(|i| i.modifiers.shift) {
                0.2
            } else {
                1.0
            };
            let next = (*value as f32 + scroll / 50.0 * range / 20.0 * fine).clamp(0.0, range);
            *value = next.round() as u8;
            ui.ctx().input_mut(|input| {
                input.raw_scroll_delta = Vec2::ZERO;
                input.smooth_scroll_delta = Vec2::ZERO;
            });
        }
    }
}

/// Returns true when clicked.
pub(super) fn remove_button(
    ui: &mut Ui,
    painter: &Painter,
    slot: Rect,
    offset: usize,
    base: Color32,
) -> bool {
    let center = slot.center_top() + Vec2::new(DIAL_R + 4.0, 6.0);
    let rect = Rect::from_center_size(center, Vec2::splat(18.0));
    let response = ui
        .interact(rect, Id::new(("knob-remove", offset)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Remove from panel");
    let ink = if response.hovered() {
        base
    } else {
        base.gamma_multiply(0.6)
    };
    if response.hovered() {
        painter.circle_filled(center, 8.0, Color32::from_white_alpha(18));
    }
    let arm = Vec2::splat(3.2);
    painter.line_segment([center - arm, center + arm], stroke(1.2, ink));
    let other = Vec2::new(3.2, -3.2);
    painter.line_segment([center - other, center + other], stroke(1.2, ink));
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::scale10;

    #[test]
    fn raw_bytes_map_to_the_zero_to_ten_scale() {
        assert_eq!(scale10(0), "0.0");
        assert_eq!(scale10(128), "5.0");
        assert_eq!(scale10(200), "7.8");
        assert_eq!(scale10(255), "10.0");
    }
}
