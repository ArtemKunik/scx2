//! The signal chain: four equal bays, in order, on one stage.
//!
//! The board is an index, not a control surface. Each bay states what is in
//! the slot and what it is set to; clicking opens the focused editor, where
//! the hardware is drawn at full size. Equal columns, one hairline between
//! them, and a single lamp per slot keep the row symmetrical.

use eframe::egui::{Align2, Color32, CursorIcon, Id, Pos2, Rect, Sense, Ui, Vec2};

use super::art::Art;
use super::paint::{elided, spaced};
use super::theme::*;
use super::{dial, fx, App};
use crate::models;
use crate::protocol::{self, Kind, BANK_LIVE};

pub(super) const PEDAL_H: f32 = 196.0;

const PAD: f32 = 18.0;

impl App {
    pub(super) fn pedals(&mut self, ui: &mut Ui, _art: &Art, preset: &protocol::Preset, width: f32) {
        let (stage, _) = ui.allocate_exact_size(Vec2::new(width, PEDAL_H), Sense::hover());
        let painter = ui.painter().clone();

        painter.rect_filled(stage, 6.0, Color32::from_rgb(7, 7, 9));
        painter.rect_stroke(stage, 6.0, stroke(1.0, Color32::from_white_alpha(14)));

        let editable = !self.connected || preset.bank == BANK_LIVE;
        let inner = stage.shrink(PAD);
        let column = inner.width() / 4.0;
        let chain = [
            (Kind::Stomp, "Stomp"),
            (Kind::Mod, "Modulation"),
            (Kind::Delay, "Delay"),
            (Kind::Reverb, "Reverb"),
        ];
        let mut loads = Vec::new();
        let mut toggles = Vec::new();
        let mut opens = Vec::new();

        for (index, (kind, title)) in chain.into_iter().enumerate() {
            let slot = Rect::from_min_size(
                Pos2::new(inner.left() + index as f32 * column, inner.top()),
                Vec2::new(column, inner.height()),
            );
            if index > 0 {
                painter.line_segment(
                    [
                        Pos2::new(slot.left(), slot.top() + 2.0),
                        Pos2::new(slot.left(), slot.bottom() - 2.0),
                    ],
                    stroke(1.0, Color32::from_white_alpha(14)),
                );
            }
            let cell = Rect::from_min_max(
                Pos2::new(slot.left() + if index > 0 { 18.0 } else { 0.0 }, slot.top()),
                Pos2::new(slot.right() - 18.0, slot.bottom()),
            );

            let block = preset.block(kind);
            let model = block.and_then(|message| message.model()).unwrap_or(0);
            let loaded = model != 0;
            let can_open = editable || loaded;
            let response = ui
                .interact(slot, Id::new(("fx-slot", kind.label())), Sense::click())
                .on_hover_cursor(if can_open {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Default
                });
            let bypassed = block.is_some_and(|message| message.byte(protocol::OFF_BYPASS) != 0);
            let name = if loaded {
                models::model_name(kind, model).unwrap_or("Unknown")
            } else {
                "Empty"
            };
            let look = fx::look(kind, model).filter(|_| loaded);

            if response.hovered() && can_open {
                painter.rect_filled(
                    cell.expand2(Vec2::new(10.0, 4.0)),
                    4.0,
                    Color32::from_white_alpha(4),
                );
                painter.line_segment(
                    [
                        Pos2::new(cell.left(), cell.top() + 1.0),
                        Pos2::new(cell.right(), cell.top() + 1.0),
                    ],
                    stroke(1.0, AMBER.gamma_multiply(0.7)),
                );
            }

            // Bay number and function, the way a patchbay is labelled.
            spaced(
                &painter,
                cell.left_top() + Vec2::new(0.0, 0.0),
                Align2::LEFT_TOP,
                &format!("{:02}", index + 1),
                mono(9.0),
                TEXT_3,
                0.0,
            );
            spaced(
                &painter,
                cell.left_top() + Vec2::new(24.0, 0.0),
                Align2::LEFT_TOP,
                &title.to_uppercase(),
                medium(8.5),
                if response.hovered() { TEXT_2 } else { TEXT_3 },
                1.8,
            );

            // The lamp: lit when the effect is on, dark when bypassed.
            if loaded && !editable {
                painter.circle_filled(
                    Pos2::new(cell.right() - 6.0, cell.top() + 7.0),
                    2.4,
                    if bypassed {
                        Color32::from_white_alpha(30)
                    } else {
                        AMBER
                    },
                );
            }

            // The name of what is in the bay.
            let name_galley = elided(
                &painter,
                name,
                if loaded {
                    semibold(16.0)
                } else {
                    regular(16.0)
                },
                if loaded { TEXT } else { TEXT_3 },
                cell.width() - if loaded && editable { 56.0 } else { 8.0 },
            );
            painter.galley(cell.left_top() + Vec2::new(0.0, 30.0), name_galley, TEXT);

            // Its state, in figures. This is the useful part of the artwork.
            if let Some(look) = &look {
                let frame = block.map(|message| *message.as_bytes()).unwrap_or([0; 64]);
                let mut text = String::new();
                for knob in 0..look.knobs.min(3) {
                    if let Some(label) = look.labels.get(knob) {
                        let value = frame
                            .get(protocol::OFF_PARAMS + knob)
                            .copied()
                            .unwrap_or(0);
                        if !text.is_empty() {
                            text.push_str("   ");
                        }
                        text.push_str(label);
                        text.push(' ');
                        text.push_str(&dial::scale10(value));
                    }
                }
                let settings = elided(
                    &painter,
                    &text,
                    mono(9.0),
                    if bypassed { TEXT_3 } else { TEXT_2 },
                    cell.width() - 8.0,
                );
                painter.galley(cell.left_top() + Vec2::new(0.0, 56.0), settings, TEXT_2);

                // The model's character, one word, under the figures.
                if !bypassed {
                    spaced(
                        &painter,
                        cell.left_top() + Vec2::new(0.0, 74.0),
                        Align2::LEFT_TOP,
                        look.sub,
                        medium(7.5),
                        TEXT_3,
                        1.6,
                    );
                }
            } else {
                spaced(
                    &painter,
                    cell.left_top() + Vec2::new(0.0, 58.0),
                    Align2::LEFT_TOP,
                    if editable { "CLICK TO LOAD" } else { "EMPTY" },
                    medium(8.0),
                    TEXT_3,
                    1.4,
                );
            }

            // The bay number, large and quiet, as a graphic anchor.
            spaced(
                &painter,
                Pos2::new(cell.right() - 2.0, cell.bottom() - 4.0),
                Align2::RIGHT_BOTTOM,
                &format!("{:02}", index + 1),
                mono(44.0),
                Color32::from_white_alpha(9),
                0.0,
            );

            // The switch, as a pill that says what it will do.
            let mut power_clicked = false;
            if loaded && editable {
                let pill = Rect::from_min_size(
                    Pos2::new(cell.right() - 44.0, cell.top() + 14.0),
                    Vec2::new(44.0, 18.0),
                );
                let power = ui
                    .interact(pill, Id::new(("fx-power", kind.label())), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if bypassed {
                        "Switch this effect on. Its settings are kept."
                    } else {
                        "Switch this effect off. Its settings are kept."
                    });
                let (fill, ink) = if bypassed {
                    (Color32::TRANSPARENT, TEXT_3)
                } else {
                    (AMBER.gamma_multiply(0.14), AMBER)
                };
                painter.rect_filled(pill, 3.0, if power.hovered() { HAIRLINE } else { fill });
                painter.rect_stroke(
                    pill,
                    3.0,
                    stroke(1.0, if bypassed { HAIRLINE } else { AMBER.gamma_multiply(0.5) }),
                );
                painter.text(
                    pill.center(),
                    Align2::CENTER_CENTER,
                    if bypassed { "OFF" } else { "ON" },
                    medium(7.5),
                    ink,
                );
                if power.clicked() {
                    power_clicked = true;
                    toggles.push((kind, u8::from(!bypassed)));
                }
            }

            // Remove, quietly, only on hover.
            let mut remove = false;
            if loaded && editable && response.hovered() {
                let center = Pos2::new(cell.right() - 50.0, cell.top() + 7.0);
                let cross = ui
                    .interact(
                        Rect::from_center_size(center, Vec2::splat(16.0)),
                        Id::new(("fx-remove", kind.label())),
                        Sense::click(),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Remove this effect");
                let ink = if cross.hovered() { AMBER } else { TEXT_3 };
                let arm = Vec2::splat(3.0);
                painter.line_segment([center - arm, center + arm], stroke(1.0, ink));
                painter.line_segment(
                    [center - Vec2::new(3.0, -3.0), center + Vec2::new(3.0, -3.0)],
                    stroke(1.0, ink),
                );
                if cross.clicked() {
                    remove = true;
                }
            }

            let mut open = false;
            let mut open_list = !loaded;
            let tip = if loaded {
                let slot_text = block
                    .and_then(|message| message.slot())
                    .map(|slot| format!(", slot {slot}"))
                    .unwrap_or_default();
                let action = if editable {
                    "Click for the big controls. Right-click for more."
                } else {
                    "Choose the Live Buffer to edit effects."
                };
                let state = if bypassed { " · off" } else { "" };
                format!("{name} — {title}{slot_text}{state}\n{action}")
            } else if editable {
                format!("{title}: click to load an effect")
            } else {
                format!("{title}: choose the Live Buffer to edit effects")
            };
            let response = response.on_hover_text(tip);

            if editable {
                let _ = response.context_menu(|ui| {
                    ui.set_min_width(190.0);
                    if ui
                        .button(if loaded {
                            "Open controls"
                        } else {
                            "Load effect…"
                        })
                        .clicked()
                    {
                        open = true;
                        ui.close_menu();
                    }
                    if loaded && ui.button("Change effect…").clicked() {
                        open = true;
                        open_list = true;
                        ui.close_menu();
                    }
                    if loaded && ui.button("Remove effect").clicked() {
                        remove = true;
                        ui.close_menu();
                    }
                });
            }
            if response.clicked() && can_open && !power_clicked && !remove {
                open = true;
            }
            if open {
                opens.push((kind, open_list));
            }
            if remove {
                loads.push((kind, 0));
            }
        }

        for (kind, model) in loads {
            self.set_effect_model(kind, model);
        }
        for (kind, value) in toggles {
            self.apply_edit(kind, protocol::OFF_BYPASS, value);
        }
        if let Some((kind, list)) = opens.into_iter().next() {
            self.fx_editor = Some(kind);
            self.fx_editor_list = list;
            self.fx_editor_armed = false;
        }
    }
}
