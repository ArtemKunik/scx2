//! The library rail: every preset in the amp, searchable, plus the connection
//! lamp at the foot.
//!
//! A row is a slot number, a name and the chain it holds. Selection is a thin
//! amber rule and a lifted surface -- never a filled block of colour.

use eframe::egui::{
    self, Align2, Color32, CursorIcon, Margin, Pos2, Rect, Sense, Ui, Vec2,
};

use super::paint::{elided, spaced};
use super::store::StoreMode;
use super::theme::*;
use super::toolbar::{tool_button, ButtonKind};
use super::App;
use crate::models;
use crate::protocol::{self, Kind, BANK_AMP, BANK_FX, BANK_LIVE};

struct Row {
    key: (u8, u8),
    slot: String,
    name: String,
    detail: String,
}

impl App {
    fn rows(&self, bank: u8) -> Vec<Row> {
        self.dump
            .bank(bank)
            .map(|preset| {
                let live = bank == BANK_LIVE;
                let name = if live {
                    "Live Buffer".to_string()
                } else if preset.name.is_empty() {
                    format!("Empty {}", preset.index)
                } else {
                    preset.name.clone()
                };
                let chain = subtitle(preset);
                Row {
                    key: (preset.bank, preset.index),
                    slot: if live {
                        "◉".to_string()
                    } else {
                        format!("{:02}", preset.index)
                    },
                    // A detail line that only repeats the name is just noise.
                    detail: if chain == name { String::new() } else { chain },
                    name,
                }
            })
            .collect()
    }

    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        egui::TopBottomPanel::bottom("connection")
            .exact_height(if self.connected { 62.0 } else { 100.0 })
            .frame(
                egui::Frame::none()
                    .fill(SIDEBAR)
                    .inner_margin(Margin::symmetric(20.0, 14.0)),
            )
            .show_inside(ui, |ui| self.connection(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(SIDEBAR))
            .show_inside(ui, |ui| {
                let total = self.dump.bank(BANK_AMP).count() + self.dump.bank(BANK_FX).count();
                self.library_header(ui, total);
                self.library(ui);
            });
    }

    fn library_header(&mut self, ui: &mut Ui, total: usize) {
        ui.add_space(16.0);
        let (line, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), 20.0),
            Sense::hover(),
        );
        let painter = ui.painter();
        spaced(
            painter,
            Pos2::new(line.left() + 20.0, line.center().y),
            Align2::LEFT_CENTER,
            "LIBRARY",
            medium(9.0),
            TEXT_3,
            1.8,
        );
        painter.text(
            Pos2::new(line.right() - 20.0, line.center().y),
            Align2::RIGHT_CENTER,
            format!("{total:02}"),
            mono(10.0),
            TEXT_3,
        );
        ui.add_space(16.0);

        // An underlined field: one line of chrome, no box.
        let width = ui.available_width() - 40.0;
        if width > 40.0 {
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                let search_id = egui::Id::new("library-search");
                if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
                    ui.memory_mut(|memory| memory.request_focus(search_id));
                }
                let response = ui.add_sized(
                    Vec2::new(width, 26.0),
                    egui::TextEdit::singleline(&mut self.query)
                        .id(search_id)
                        .frame(false)
                        .hint_text(
                            egui::RichText::new("Search  ·  Ctrl F")
                                .font(regular(12.0))
                                .color(TEXT_3),
                        )
                        .text_color(TEXT)
                        .font(regular(12.5))
                        .margin(Margin::symmetric(0.0, 4.0)),
                );
                if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.query.clear();
                    ui.memory_mut(|memory| memory.surrender_focus(search_id));
                }
                let rect = response.rect;
                let ink = if response.has_focus() {
                    AMBER
                } else {
                    HAIRLINE
                };
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left(), rect.bottom() + 2.0),
                        Pos2::new(rect.right(), rect.bottom() + 2.0),
                    ],
                    stroke(1.0, ink),
                );
                if !self.query.is_empty() {
                    let clear = Rect::from_center_size(
                        Pos2::new(rect.right() - 8.0, rect.center().y),
                        16.0 * Vec2::splat(1.0),
                    );
                    let hit = ui
                        .interact(clear, egui::Id::new("clear-search"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Clear search");
                    ui.painter().text(
                        clear.center(),
                        Align2::CENTER_CENTER,
                        "×",
                        regular(12.0),
                        if hit.hovered() { TEXT } else { TEXT_3 },
                    );
                    if hit.clicked() {
                        self.query.clear();
                    }
                }
            });
        }
        ui.add_space(20.0);
    }

    fn library(&mut self, ui: &mut Ui) {
        let query = self.query.to_lowercase();
        let matches = |row: &Row| {
            query.is_empty()
                || row.name.to_lowercase().contains(&query)
                || row.detail.to_lowercase().contains(&query)
        };
        let sections = [
            ("LIVE", self.rows(BANK_LIVE)),
            ("AMP PRESETS", self.rows(BANK_AMP)),
            ("FX PRESETS", self.rows(BANK_FX)),
        ];
        let selected = self.selected;
        let mut clicked = None;
        let mut rename = None;
        let mut info = None;
        let mut action = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                let mut shown_any = false;
                for (title, rows) in &sections {
                    let visible: Vec<&Row> = rows.iter().filter(|row| matches(row)).collect();
                    if visible.is_empty() {
                        continue;
                    }
                    shown_any = true;
                    ui.add_space(10.0);
                    let clicked_action = section_header(ui, title, visible.len(), |index| match index {
                        0 => match *title {
                            "LIVE" => Some(("IMPORT", "Copy modules from a preset into the live buffer")),
                            "AMP PRESETS" => {
                                Some(("SAVE VOICE", "Save the amp, cabinet and stomp into a voice slot"))
                            }
                            "FX PRESETS" => {
                                Some(("SAVE FX", "Save mod, delay and reverb into an FX preset"))
                            }
                            _ => None,
                        },
                        _ => None,
                    });
                    if clicked_action.is_some() {
                        action = clicked_action;
                    }
                    for row in visible {
                        let mut response = preset_row(ui, row, selected == row.key);
                        let stored = row.key.0 != BANK_LIVE;
                        if stored {
                            response = response.on_hover_text(
                                "Click to load this preset into the live buffer",
                            );
                        }
                        if response.clicked() {
                            clicked = Some(row.key);
                        }
                        if stored {
                            response.context_menu(|ui| {
                                if ui.button("Rename…").clicked() {
                                    rename = Some(row.key);
                                    ui.close_menu();
                                }
                                if ui.button("Preset Info…").clicked() {
                                    info = Some(row.key);
                                    ui.close_menu();
                                }
                            });
                        }
                    }
                }
                if !shown_any {
                    ui.add_space(26.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("Nothing matches")
                                .font(regular(12.0))
                                .color(TEXT_3),
                        );
                    });
                }
                ui.add_space(16.0);
            });

        if let Some(label) = action {
            match label {
                "IMPORT" => self.open_import_dialog(),
                "SAVE VOICE" => self.open_sub_preset(StoreMode::Voice),
                "SAVE FX" => self.open_sub_preset(StoreMode::Effects),
                _ => {}
            }
        }
        if let Some(key) = clicked {
            if !self.load_preset(key) {
                self.selected = key;
            }
        }
        if let Some((bank, index)) = rename {
            self.open_rename_dialog(bank, index);
        }
        if let Some((bank, index)) = info {
            self.open_preset_info(bank, index);
        }
    }

    fn connection(&mut self, ui: &mut Ui) {
        let top = ui.max_rect().left_top();
        ui.painter().line_segment(
            [
                Pos2::new(top.x - 20.0, top.y - 14.0),
                Pos2::new(top.x + ui.max_rect().width() + 20.0, top.y - 14.0),
            ],
            stroke(1.0, Color32::from_white_alpha(12)),
        );
        let (title, color) = if self.connected {
            ("CONNECTED", TEXT_2)
        } else if self.connecting {
            ("CONNECTING", TEXT_2)
        } else {
            ("OFFLINE", TEXT_3)
        };
        ui.spacing_mut().item_spacing.y = 4.0;
        let (dot, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
        ui.painter()
            .circle_filled(Pos2::new(dot.left() + 3.0, dot.center().y), 3.0, if self.connected {
                AMBER
            } else {
                TEXT_3
            });
        spaced(
            ui.painter(),
            Pos2::new(dot.left() + 14.0, dot.center().y),
            Align2::LEFT_CENTER,
            title,
            medium(8.5),
            color,
            1.6,
        );

        let detail = match (&self.banner, self.connected) {
            (Some(banner), true) => format!("Firmware {banner}"),
            _ => self.source.clone(),
        };
        let response = ui.add(
            egui::Label::new(
                egui::RichText::new(detail)
                    .font(mono(9.5))
                    .color(TEXT_3),
            )
            .truncate(true),
        );
        response.on_hover_text(self.source.clone());

        if !self.connected {
            ui.add_space(8.0);
            let enabled = !self.connecting;
            if tool_button(ui, "Connect", enabled, ButtonKind::Plain).clicked() {
                self.connect(None);
            }
        }
    }
}

/// A section rule: label, count, and the actions that belong to that bank.
fn section_header(
    ui: &mut Ui,
    title: &str,
    count: usize,
    action_at: impl Fn(usize) -> Option<(&'static str, &'static str)>,
) -> Option<&'static str> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
        let title_galley = {
            let mut job = egui::text::LayoutJob::default();
            job.append(
                title,
                0.0,
                egui::text::TextFormat {
                    font_id: medium(8.5),
                    color: TEXT_3,
                    extra_letter_spacing: 1.8,
                    ..Default::default()
                },
            );
            ui.painter().layout_job(job)
        };
        ui.painter()
            .galley(rect.left_top(), title_galley.clone(), TEXT_3);
        ui.painter().text(
            Pos2::new(
                rect.left() + title_galley.size().x + 10.0,
                rect.center().y,
            ),
            Align2::LEFT_CENTER,
            format!("{count:02}"),
            mono(9.0),
            TEXT_3.gamma_multiply(0.8),
        );

        let mut right = rect.right() - 20.0;
        for index in (0..2).rev() {
            let Some((label, tip)) = action_at(index) else {
                continue;
            };
            if right - rect.left() < 64.0 {
                break;
            }
            let galley = ui
                .painter()
                .layout_no_wrap(label.to_string(), medium(8.5), TEXT_2);
            let w = galley.size().x + 10.0;
            let hit = Rect::from_min_max(
                Pos2::new(right - w, rect.top() - 4.0),
                Pos2::new(right, rect.bottom() + 4.0),
            );
            let response = ui
                .interact(hit, egui::Id::new(("section-action", title, label)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip);
            let ink = if response.hovered() { AMBER } else { TEXT_2 };
            ui.painter().galley(
                Pos2::new(right - w + 5.0, rect.center().y - galley.size().y / 2.0),
                galley,
                ink,
            );
            if response.clicked() {
                clicked = Some(label);
            }
            right -= w + 10.0;
        }
    });
    clicked
}

fn preset_row(ui: &mut Ui, row: &Row, selected: bool) -> egui::Response {
    let has_detail = !row.detail.is_empty();
    let height = if has_detail { 44.0 } else { 36.0 };
    let (full, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
    let rect = Rect::from_min_max(
        Pos2::new(full.left() + 20.0, full.top()),
        Pos2::new(full.right() - 14.0, full.bottom()),
    );
    let painter = ui.painter();

    if selected {
        painter.rect_filled(rect, 0.0, RAISED);
        painter.rect_filled(
            Rect::from_min_size(rect.left_top(), Vec2::new(2.0, rect.height())),
            0.0,
            AMBER,
        );
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, Color32::from_white_alpha(4));
    }

    painter.text(
        Pos2::new(rect.left() + 24.0, rect.center().y),
        Align2::RIGHT_CENTER,
        &row.slot,
        mono(10.0),
        if selected { AMBER } else { TEXT_3 },
    );

    let x = rect.left() + 38.0;
    let width = rect.right() - x - 6.0;
    let name_y = if has_detail {
        rect.top() + 7.0
    } else {
        (rect.center().y - 8.0).max(rect.top())
    };
    let name = elided(
        painter,
        &row.name,
        if selected {
            semibold(13.0)
        } else {
            regular(13.0)
        },
        if selected { TEXT } else { TEXT_2 },
        width,
    );
    painter.galley(Pos2::new(x, name_y), name, TEXT);
    if has_detail {
        let detail = elided(painter, &row.detail, regular(10.5), TEXT_3, width);
        painter.galley(Pos2::new(x, rect.top() + 26.0), detail, TEXT_3);
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

fn subtitle(preset: &protocol::Preset) -> String {
    let parts: Vec<&str> = [Kind::Amp, Kind::Mod, Kind::Delay, Kind::Reverb]
        .into_iter()
        .filter_map(|kind| {
            let model = preset.block(kind)?.model()?;
            (model != 0).then(|| models::model_name(kind, model).unwrap_or("?"))
        })
        .collect();
    parts.join(" · ")
}
