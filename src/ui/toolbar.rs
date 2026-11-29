//! The header: the wordmark, the sound being edited, and the few actions that
//! deserve to be on screen. Everything else lives in one menu.
//!
//! The header is intentionally quiet. A single amber button is the one thing
//! the eye should land on; the rest is type and hairlines.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Id, Layout, Pos2, Rect, Sense, Ui, Vec2,
};

use super::paint::{elided, spaced};
use super::store::StoreMode;
use super::theme::*;
use super::App;
use crate::protocol::{BANK_AMP, BANK_FX, BANK_LIVE};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ButtonKind {
    /// A quiet button: hairline, ink text, no fill until hover.
    Plain,
    /// The one action that matters.
    Primary,
}

pub(super) fn tool_button(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    kind: ButtonKind,
) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_string(), semibold(12.0), Color32::PLACEHOLDER);
    let size = Vec2::new(galley.size().x + 26.0, 32.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();

    let (fill, ink, border) = match (kind, enabled) {
        (ButtonKind::Primary, true) if pressed => (
            Color32::from_rgb(222, 148, 48),
            AMBER_INK,
            Color32::TRANSPARENT,
        ),
        (ButtonKind::Primary, true) if hovered => (
            Color32::from_rgb(255, 196, 110),
            AMBER_INK,
            Color32::TRANSPARENT,
        ),
        (ButtonKind::Primary, true) => (AMBER, AMBER_INK, Color32::TRANSPARENT),
        (_, false) => (Color32::TRANSPARENT, TEXT_3.gamma_multiply(0.7), HAIRLINE_SOFT),
        (_, true) if hovered => (RAISED, TEXT, HAIRLINE),
        (_, true) => (Color32::TRANSPARENT, TEXT_2, HAIRLINE),
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, fill);
    if border != Color32::TRANSPARENT {
        painter.rect_stroke(rect, 4.0, stroke(1.0, border));
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// A labelled, quiet command in the header: caps, tracked, no box until hover.
fn text_button(ui: &mut Ui, label: &str, enabled: bool, tip: &str) -> egui::Response {
    let galley = ui.painter().layout_job(egui::text::LayoutJob::single_section(
        label.to_string(),
        egui::TextFormat {
            font_id: medium(9.0),
            color: Color32::PLACEHOLDER,
            extra_letter_spacing: 1.5,
            ..Default::default()
        },
    ));
    let size = Vec2::new(galley.size().x + 16.0, 32.0);
    let (rect, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && response.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 4.0, RAISED);
    }
    let ink = if !enabled {
        TEXT_3.gamma_multiply(0.55)
    } else if hovered {
        TEXT
    } else {
        TEXT_2
    };
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, ink);
    if enabled {
        response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(tip)
    } else {
        response
    }
}

impl App {
    /// Draw the header. Returns the rect of the primary action, so a test can
    /// click it the way a hand would.
    pub(super) fn toolbar(&mut self, ui: &mut Ui) -> Rect {
        let key = self.selected;
        let preset = self.dump.get(key.0, key.1);
        let title = match preset {
            Some(_) if key.0 == BANK_LIVE => "Live Buffer".to_string(),
            Some(preset) if !preset.name.is_empty() => preset.name.clone(),
            Some(preset) => format!("Preset {}", preset.index),
            None => "No preset selected".to_string(),
        };
        let dirty = self.dirty();
        let has_preset = preset.is_some();
        let (place, place_ink) = if !self.connected {
            (format!("Offline · {}", self.source), TEXT_3)
        } else if self.on_clean_channel() {
            (
                "Clean Channel · choose a Channel 2 voice for stompboxes".to_string(),
                AMBER,
            )
        } else {
            (
                match key.0 {
                    BANK_LIVE => "What the amp is playing now".to_string(),
                    BANK_AMP => format!("Amp preset {} · stored on the amp", key.1),
                    BANK_FX => format!("FX preset {} · stored on the amp", key.1),
                    _ => String::new(),
                },
                TEXT_3,
            )
        };

        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        painter.line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 0.5),
                Pos2::new(rect.right(), rect.bottom() - 0.5),
            ],
            stroke(1.0, HAIRLINE_SOFT),
        );

        // The wordmark. Set in caps with open tracking, the way a front panel
        // is silkscreened.
        spaced(
            &painter,
            Pos2::new(rect.left(), rect.center().y - 9.0),
            Align2::LEFT_CENTER,
            "SCX2",
            semibold(16.0),
            TEXT,
            3.2,
        );
        spaced(
            &painter,
            Pos2::new(rect.left(), rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            "SUPER CHAMP X2",
            medium(8.5),
            TEXT_3,
            2.0,
        );
        let divider_x = rect.left() + 74.0;
        painter.line_segment(
            [
                Pos2::new(divider_x, rect.center().y - 16.0),
                Pos2::new(divider_x, rect.center().y + 16.0),
            ],
            stroke(1.0, HAIRLINE),
        );

        // The sound being edited. Painted directly so it sits exactly on the
        // header's optical centre, whatever the platform's font metrics are.
        let title_x = rect.left() + 106.0;
        let dot_room = if dirty { 12.0 } else { 0.0 };
        if dirty {
            painter.circle_filled(Pos2::new(title_x - 8.0, rect.center().y - 8.0), 2.6, AMBER);
        }
        painter.text(
            Pos2::new(title_x + dot_room, rect.center().y - 8.0),
            Align2::LEFT_CENTER,
            &title,
            semibold(22.0),
            TEXT,
        );
        painter.text(
            Pos2::new(title_x, rect.center().y + 14.0),
            Align2::LEFT_CENTER,
            &place,
            regular(11.0),
            place_ink,
        );

        // The actions, on the same optical line, right-aligned.
        let mut primary = Rect::NOTHING;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let save = tool_button(ui, "Save to Amp", has_preset, ButtonKind::Primary)
                .on_hover_text("Write this sound into a slot · Ctrl+Shift+S");
            primary = save.rect;
            if save.clicked() {
                self.open_store_dialog();
            }
            ui.add_space(6.0);
            let more = ui.menu_button(
                egui::RichText::new("···").font(medium(13.0)).color(TEXT_2),
                |ui| {
                    ui.set_width(274.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    section(ui, "PRESET");
                    if menu_row(ui, "Open…", "Ctrl O", true) {
                        self.open_dialog();
                        ui.close_menu();
                    }
                    if menu_row(ui, "Save As…", "Ctrl S", true) {
                        self.save_dialog();
                        ui.close_menu();
                    }
                    if menu_row(ui, "Save Backup", "", true) {
                        self.save_backup();
                        ui.close_menu();
                    }
                    if menu_row(ui, "Save Channel 1…", "", true) {
                        self.open_sub_preset(StoreMode::Clean);
                        ui.close_menu();
                    }
                    if menu_row(ui, "Restore Backup…", "", true) {
                        self.open_restore_dialog();
                        ui.close_menu();
                    }
                    if menu_row(ui, "Import Modules…", "", true) {
                        self.open_import_dialog();
                        ui.close_menu();
                    }
                    section(ui, "WORKSPACE");
                    if menu_row(ui, "Tuner", "", true) {
                        self.show_tuner = !self.show_tuner;
                        if self.show_tuner {
                            self.tuner.start(None);
                        } else {
                            self.tuner.stop();
                            self.amp_job = None;
                            self.amp_note = None;
                        }
                        ui.close_menu();
                    }
                    if menu_row(ui, "Recorder", "", true) {
                        self.show_recorder = !self.show_recorder;
                        if !self.show_recorder {
                            self.recorder.stop();
                        }
                        ui.close_menu();
                    }
                    if menu_row(ui, "MIDI Foot Controller…", "", true) {
                        self.open_midi_window();
                        ui.close_menu();
                    }
                    if !self.connected && !self.pending().is_empty() {
                        section(ui, "EDIT");
                        if menu_row(ui, "Revert All Changes", "", true) {
                            self.begin_edit();
                            self.dump = self.original.clone();
                            self.pending_live.clear();
                            self.status = "Changes reverted".into();
                            ui.close_menu();
                        }
                    }
                },
            );
            more.response.on_hover_text("All actions");
            ui.add_space(2.0);
            if text_button(ui, "REDO", !self.future.is_empty(), "Redo · Ctrl+Shift+Z").clicked() {
                self.redo();
            }
            ui.add_space(6.0);
            if text_button(ui, "UNDO", !self.history.is_empty(), "Undo · Ctrl+Z").clicked() {
                self.undo();
            }
        });
        primary
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        let y = rect.center().y;

        if let Some(error) = self.error.clone() {
            let cross = Pos2::new(rect.left() + 6.0, y);
            painter.text(cross, Align2::CENTER_CENTER, "×", regular(13.0), ERROR);
            let dismiss = ui
                .interact(
                    Rect::from_center_size(cross, Vec2::splat(18.0)),
                    Id::new("dismiss-error"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Dismiss");
            let headline = error.lines().next().unwrap_or_default();
            let galley = elided(&painter, headline, regular(11.0), ERROR, rect.width() - 40.0);
            let area = Rect::from_min_size(
                Pos2::new(rect.left() + 18.0, y - galley.size().y / 2.0),
                galley.size(),
            );
            painter.galley(area.min, galley, ERROR);
            ui.interact(area, Id::new("error-text"), Sense::hover())
                .on_hover_text(error);
            if dismiss.clicked() {
                self.error = None;
            }
            return;
        }

        // The lamp carries the connection; the text carries the last action.
        let lamp = Pos2::new(rect.left() + 5.0, y);
        painter.circle_filled(lamp, 3.0, if self.connected { AMBER } else { TEXT_3 });
        if self.connected {
            painter.circle_filled(lamp, 7.0, AMBER.gamma_multiply(0.10));
        }
        let galley = elided(
            &painter,
            &self.status,
            regular(11.0),
            if self.connected { TEXT_2 } else { TEXT_3 },
            rect.width() * 0.62,
        );
        painter.galley(
            Pos2::new(rect.left() + 16.0, y - galley.size().y / 2.0),
            galley,
            TEXT_3,
        );

        if !self.connected && !self.connecting {
            if tool_button(ui, "Connect", true, ButtonKind::Plain).clicked() {
                self.connect(None);
            }
        } else {
            painter.text(
                Pos2::new(rect.right(), y),
                Align2::RIGHT_CENTER,
                "Drop a backup or .fuse file to open it",
                regular(11.0),
                TEXT_3.gamma_multiply(0.85),
            );
        }
    }
}

fn section(ui: &mut Ui, label: &str) {
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    spaced(
        ui.painter(),
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        medium(8.5),
        TEXT_3,
        1.8,
    );
}

fn menu_row(ui: &mut Ui, label: &str, shortcut: &str, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 30.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hovered = enabled && response.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 4.0, HAIRLINE_SOFT);
    }
    let ink = if enabled { TEXT } else { TEXT_3 };
    ui.painter().text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        regular(12.5),
        ink,
    );
    if !shortcut.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            mono(9.5),
            TEXT_3,
        );
    }
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    enabled && response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Dump;

    /// The header is the only way into the store, so a click on the amber
    /// button must open the dialog — no pointer, no save.
    #[test]
    fn clicking_the_primary_action_opens_the_store_dialog() {
        fn frame(
            ctx: &egui::Context,
            app: &mut App,
            screen: egui::Rect,
            events: Vec<egui::Event>,
        ) -> Rect {
            let mut rect = Rect::NOTHING;
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run(input, |ctx| {
                egui::TopBottomPanel::top("toolbar")
                    .exact_height(78.0)
                    .frame(
                        egui::Frame::none()
                            .inner_margin(egui::Margin::symmetric(28.0, 0.0)),
                    )
                    .show(ctx, |ui| {
                        rect = app.toolbar(ui);
                    });
            });
            rect
        }

        let ctx = egui::Context::default();
        super::super::theme::install(&ctx);
        let mut app = App::fresh(ctx.clone());
        let mut dump = Dump::new();
        dump.add_raw(&crate::protocol::name_change(BANK_AMP, 1, "one"));
        app.dump = dump;
        app.selected = (BANK_AMP, 1);

        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 900.0));
        let rect = frame(&ctx, &mut app, screen, Vec::new());
        assert!(screen.contains_rect(rect), "the button is on screen: {rect:?}");
        let center = rect.center();

        frame(
            &ctx,
            &mut app,
            screen,
            vec![
                egui::Event::PointerMoved(center),
                egui::Event::PointerButton {
                    pos: center,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
            ],
        );
        frame(
            &ctx,
            &mut app,
            screen,
            vec![egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            }],
        );

        assert!(
            app.store.is_some(),
            "the click must open Save to Amp, not vanish"
        );
    }
}
