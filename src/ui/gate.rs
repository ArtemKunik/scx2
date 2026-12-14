//! The amp's built-in noise gate: Threshold and Depth, the two controls FUSE
//! puts under the amp's own knobs.
//!
//! The gate is part of the amp, not a pedal, so it is not one of the four
//! effect bays. It sits on its own strip between the cabinet and the pedalboard,
//! always visible, with the same dials as the front panel.
//!
//! Depth is direct-control index `0x09`. Threshold lives in the amp block at
//! offset 47 and has no single-byte index, so changing it is a block write plus
//! the execute frame -- the same path the phone app uses.

use eframe::egui::{Align2, Color32, Pos2, Rect, Sense, Ui, Vec2};

use super::app::Knob;
use super::dial::{knob_widget, Setting};
use super::paint::spaced;
use super::theme::*;
use super::App;
use crate::params;
use crate::protocol::{self, Kind, BANK_LIVE};

/// Height of the strip, dials included.
pub(super) const GATE_H: f32 = 156.0;

/// Room on the left for the name and the one-line explanation.
const CAPTION_W: f32 = 232.0;

const SLOT_W: f32 = 102.0;

const SLOT_H: f32 = 136.0;

const PAD: f32 = 10.0;

impl App {
    pub(super) fn noise_gate(&mut self, ui: &mut Ui, preset: &protocol::Preset, width: f32) {
        let Some(block) = preset.block(Kind::Amp) else {
            return;
        };
        let mut frame = *block.as_bytes();
        let before = frame;
        let baseline = self.baseline(preset);
        // The analogue clean channel has no DSP gate. Say so instead of letting
        // the amp silently ignore the dial.
        let clean = self.on_clean_channel();
        let editable = (!self.connected || preset.bank == BANK_LIVE) && !clean;

        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, GATE_H), Sense::hover());
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 6.0, Color32::from_rgb(7, 7, 9));
        painter.rect_stroke(rect, 6.0, stroke(1.0, Color32::from_white_alpha(14)));

        spaced(
            &painter,
            rect.left_top() + Vec2::new(18.0, 22.0),
            Align2::LEFT_TOP,
            "NOISE GATE",
            medium(9.0),
            TEXT_2,
            2.2,
        );
        painter.text(
            rect.left_top() + Vec2::new(18.0, 40.0),
            Align2::LEFT_TOP,
            "BUILT-IN",
            mono(8.5),
            TEXT_3,
        );
        let (note, ink) = if clean {
            (
                "Channel 1 is analogue:\nthe gate needs a Channel 2 voice.",
                ERROR,
            )
        } else {
            (
                "Threshold opens the gate.\nDepth clamps what gets through.",
                TEXT_3,
            )
        };
        painter.text(
            rect.left_top() + Vec2::new(18.0, 66.0),
            Align2::LEFT_TOP,
            note,
            regular(11.0),
            ink,
        );

        // The dials share the space right of the caption, centred in it.
        let area_left = rect.left() + CAPTION_W;
        let start = area_left + ((rect.right() - area_left - 2.0 * SLOT_W) / 2.0).max(0.0);
        let gate = [
            Knob {
                offset: params::GATE_THRESHOLD_OFFSET,
                label: "Threshold".into(),
            },
            Knob {
                offset: params::GATE_DEPTH_OFFSET,
                label: "Depth".into(),
            },
        ];
        for (index, knob) in gate.iter().enumerate() {
            let slot = Rect::from_min_size(
                Pos2::new(start + index as f32 * SLOT_W, rect.top() + PAD),
                Vec2::new(SLOT_W, SLOT_H),
            );
            let response = knob_widget(
                ui,
                &painter,
                slot,
                knob,
                Setting {
                    value: &mut frame[knob.offset],
                    baseline: baseline[knob.offset],
                    editable,
                    epoch: self.panel_epoch,
                    group: "noise-gate",
                },
            );
            if response.dragged() {
                self.active_offset = Some(knob.offset);
            }
        }

        self.commit(&frame, &before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models;
    use crate::protocol::{Message, Preset, AMP_TO_HOST, FRAME_MARKER, REPORT_SIZE};
    use crate::ui::worker::Cmd;
    use eframe::egui;

    fn gate_app(clean: bool) -> App {
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let mut raw = [0u8; REPORT_SIZE];
        raw[0] = FRAME_MARKER;
        raw[1] = AMP_TO_HOST;
        raw[2] = Kind::Amp.code();
        raw[6] = 1;
        let model = if clean {
            models::CLEAN_CHANNEL_MODEL
        } else {
            models::voice_model_id(3)
        };
        let [low, high] = model.to_le_bytes();
        raw[protocol::OFF_MODEL] = low;
        raw[protocol::OFF_MODEL + 1] = high;
        raw[44..=46].fill(if clean { 0 } else { 3 });
        let mut live = Preset::new(BANK_LIVE, 0);
        live.add(Message::from_bytes(raw).expect("a valid amp block"));
        let mut app = App::fresh(ctx);
        app.dump.insert(live.clone());
        app.original.insert(live);
        app.selected = (BANK_LIVE, 0);
        app.connected = true;
        app.synced = true;
        app
    }

    #[test]
    fn depth_is_direct_control_and_threshold_is_a_block_write() {
        let mut app = gate_app(false);
        let (tx, rx) = std::sync::mpsc::channel();
        app.tx = Some(tx);

        app.apply_edit(Kind::Amp, 41, 90);
        app.apply_edit(Kind::Amp, 47, 120);
        app.send_live_edits();

        let mut sent_param = None;
        let mut sent_block = None;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                Cmd::SetParam { index, value, .. } => sent_param = Some((index, value)),
                Cmd::Block { code, frame } if code == Kind::Amp.code() => {
                    sent_block = Some(frame)
                }
                _ => {}
            }
        }
        assert_eq!(
            sent_param,
            Some((0x09, 90)),
            "gate depth must go out as direct control"
        );
        let block = sent_block.expect("gate threshold must go out with the amp block");
        assert_eq!(
            block[params::GATE_THRESHOLD_OFFSET],
            params::GATE_THRESHOLD_MAX,
            "the threshold is a 0..9 choice, not a full byte"
        );
    }

    #[test]
    fn the_clean_channel_refuses_a_gate_edit() {
        let mut app = gate_app(true);
        app.apply_edit(Kind::Amp, 41, 90);
        let value = app
            .dump
            .get(BANK_LIVE, 0)
            .and_then(|preset| preset.block(Kind::Amp))
            .map(|block| block.byte(41));
        assert_eq!(value, Some(0), "the analogue channel has no DSP gate");
        assert!(
            app.error
                .as_deref()
                .unwrap_or_default()
                .contains("Clean Channel"),
            "the error must name the channel"
        );
    }

    #[test]
    fn the_gate_strip_draws_on_the_live_buffer() {
        let ctx = egui::Context::default();
        crate::ui::theme::install(&ctx);
        let app = gate_app(false);
        let preset = app.dump.get(BANK_LIVE, 0).cloned().expect("the live buffer");
        let mut app = app;
        for _ in 0..2 {
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.noise_gate(ui, &preset, 900.0);
                });
            });
        }
    }
}
