//! Desktop editor for the NUX Mighty Plug Pro.
//!
//! Everything goes through the same `nux_mpp` modules the CLI uses, so a change
//! made in either tool has identical bytes on the wire. All MIDI work runs on a
//! worker thread: the UI only sends [`Cmd`] values and polls [`Ev`] results, so
//! a slow or wedged port cannot freeze the window.
//!
//! Editing model follows the hardware: parameter changes are sent as CCs into
//! the device's volatile live buffer, and "Save to flash" writes the working
//! copy with a single `0x0B SET` frame.

use eframe::egui;
use nux_mpp::{effects, ir, midi, preset, protocol};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;

// ---------------------------------------------------------------------------
// worker protocol
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct PresetEntry {
    slot: u8,
    name: String,
    master: u8,
    payload: Vec<u8>,
}

#[derive(Clone)]
struct IrEntry {
    index: u8,
    name: String,
    occupied: bool,
}

#[derive(Clone)]
enum Cmd {
    Connect,
    Refresh,
    /// Send one controller change into the live buffer.
    Cc(u8, u8),
    /// Replay the whole working patch into the live buffer.
    ApplyPayload(Vec<u8>),
    /// Write the working copy to a flash slot (`0x0B SET`).
    SavePayload(u8, Vec<u8>),
    /// Load a backup/export file into the editor (does not write flash).
    LoadFile(PathBuf),
    Backup(PathBuf),
    UploadIr(PathBuf, u8),
}

enum Ev {
    Connected(String),
    Status(String),
    Error(String),
    Presets(Vec<PresetEntry>),
    Irs(Vec<IrEntry>),
    Loaded(Vec<u8>),
    Saved(u8, Vec<u8>),
}

fn spawn_worker() -> (Sender<Cmd>, Receiver<Ev>) {
    let (cmd_tx, cmd_rx) = channel::<Cmd>();
    let (ev_tx, ev_rx) = channel::<Ev>();
    std::thread::spawn(move || worker_loop(cmd_rx, ev_tx));
    (cmd_tx, ev_rx)
}

macro_rules! expect_conn {
    ($conn:expr, $tx:expr) => {
        match $conn.as_mut() {
            Some(c) => c,
            None => {
                let _ = $tx.send(Ev::Error("not connected".to_string()));
                continue;
            }
        }
    };
}

fn worker_loop(rx: Receiver<Cmd>, tx: Sender<Ev>) {
    let mut conn: Option<midi::Midi> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            Cmd::Connect => match midi::connect("nux") {
                Ok(c) => {
                    let name = c.input_name.clone();
                    conn = Some(c);
                    let _ = tx.send(Ev::Connected(name));
                    let _ = tx.send(Ev::Status("connected, reading presets".into()));
                    if let Some(m) = conn.as_mut() {
                        read_all(m, &tx);
                    }
                }
                Err(e) => {
                    let _ = tx.send(Ev::Error(format!("connect failed: {e}")));
                }
            },
            Cmd::Refresh => {
                let m = expect_conn!(conn, tx);
                read_all(m, &tx);
                let _ = tx.send(Ev::Status("refreshed".into()));
            }
            Cmd::Cc(cc, value) => {
                let m = expect_conn!(conn, tx);
                if let Err(e) = m.send(&preset::cc(cc, value)) {
                    let _ = tx.send(Ev::Error(format!("send CC {cc}: {e}")));
                }
            }
            Cmd::ApplyPayload(payload) => {
                let m = expect_conn!(conn, tx);
                match preset::apply(m, &payload) {
                    Ok(n) => {
                        let _ = tx.send(Ev::Status(format!(
                            "pushed {n} frames into the live buffer"
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("apply: {e}")));
                    }
                }
            }
            Cmd::SavePayload(slot, payload) => {
                let m = expect_conn!(conn, tx);
                let mut payload = payload;
                payload.truncate(preset::PRESET_LEN);
                match preset::write_full(m, slot, &payload) {
                    Ok(()) => {
                        let _ = tx.send(Ev::Status(format!(
                            "saved slot {} to flash",
                            slot + 1
                        )));
                        let _ = tx.send(Ev::Saved(slot, payload));
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("save: {e}")));
                    }
                }
            }
            Cmd::LoadFile(path) => {
                let text = match std::fs::read_to_string(&path) {
                    Ok(t) => t,
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("read {}: {e}", path.display())));
                        continue;
                    }
                };
                let value: serde_json::Value = match serde_json::from_str(&text) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("parse {}: {e}", path.display())));
                        continue;
                    }
                };
                match preset::load_restore(&value, Some(0)) {
                    Ok((payload, _)) => {
                        let _ = tx.send(Ev::Status(format!(
                            "loaded {} into the editor (not saved)",
                            path.display()
                        )));
                        let _ = tx.send(Ev::Loaded(payload));
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("load: {e}")));
                    }
                }
            }
            Cmd::Backup(path) => {
                let m = expect_conn!(conn, tx);
                let mut presets = Vec::new();
                let mut failed = None;
                for slot in 0..7u8 {
                    match preset::read_preset(m, slot) {
                        Ok(p) => presets.push(serde_json::json!({
                            "slot": slot,
                            "name": preset::name_of(&p),
                            "payload_hex": protocol::hex(&p),
                        })),
                        Err(e) => failed = Some(format!("slot {}: {e}", slot + 1)),
                    }
                }
                if let Some(e) = failed {
                    let _ = tx.send(Ev::Error(format!("backup incomplete, {e}")));
                    continue;
                }
                let value = serde_json::json!({
                    "device": "NUX Mighty Plug Pro (NMP-03)",
                    "presets": presets,
                });
                match std::fs::write(&path, serde_json::to_string_pretty(&value).unwrap_or_default()) {
                    Ok(()) => {
                        let _ = tx.send(Ev::Status(format!(
                            "backup written to {}",
                            path.display()
                        )));
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("write backup: {e}")));
                    }
                }
            }
            Cmd::UploadIr(path, slot) => {
                let m = expect_conn!(conn, tx);
                let samples = match ir::load_mono_48k(&path, ir::IR_SAMPLES) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("convert {}: {e}", path.display())));
                        continue;
                    }
                };
                match ir::upload(m, slot, &samples, true) {
                    Ok(chunks) => {
                        let _ = tx.send(Ev::Status(format!(
                            "uploaded {chunks} chunks to IR slot {}",
                            slot + 1
                        )));
                        if let Ok(names) = preset::read_ir_names(m, ir::USER_IR_FIRST, 20) {
                            let _ = tx.send(Ev::Irs(decode_irs(names)));
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(Ev::Error(format!("upload: {e}")));
                    }
                }
            }
        }
    }
}

fn decode_irs(names: Vec<(u8, Vec<u8>)>) -> Vec<IrEntry> {
    names
        .into_iter()
        .map(|(index, data)| IrEntry {
            index,
            name: preset::decode_ir_name(&data).unwrap_or_default(),
            // The reply ends [.., has_ir, 0x77].
            occupied: data.len() >= 2 && data[data.len() - 2] != 0,
        })
        .collect()
}

fn read_all(m: &mut midi::Midi, tx: &Sender<Ev>) {
    let mut presets = Vec::new();
    for slot in 0..7u8 {
        match preset::read_preset(m, slot) {
            Ok(p) => presets.push(PresetEntry {
                slot,
                name: preset::name_of(&p),
                master: p.get(preset::MASTER_OFF).copied().unwrap_or(0),
                payload: p,
            }),
            Err(e) => {
                let _ = tx.send(Ev::Error(format!("read slot {}: {e}", slot + 1)));
            }
        }
    }
    let _ = tx.send(Ev::Presets(presets));

    match preset::read_ir_names(m, ir::USER_IR_FIRST, 20) {
        Ok(names) => {
            let _ = tx.send(Ev::Irs(decode_irs(names)));
        }
        Err(e) => {
            let _ = tx.send(Ev::Error(format!("read IR names: {e}")));
        }
    }
}

// ---------------------------------------------------------------------------
// one effect block
// ---------------------------------------------------------------------------

fn block_ui(
    ui: &mut egui::Ui,
    kind: &effects::Kind,
    payload: &mut [u8],
    sends: &mut Vec<(u8, u8)>,
) {
    let head = payload[kind.head_offset];
    let index = head & 0x3F;
    let enabled = head & 0x40 == 0;
    let model_name = kind
        .model(index)
        .map(|m| m.name.clone())
        .unwrap_or_else(|| format!("model {index}"));

    let title = format!(
        "{:<11}  {}   {}",
        kind.label,
        model_name,
        if enabled { "" } else { "(bypass)" }
    );

    egui::CollapsingHeader::new(title)
        .id_source(("block", &kind.id))
        .default_open(kind.id == "amp")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Model");
                let mut sel = index;
                egui::ComboBox::from_id_source(("model", &kind.id))
                    .selected_text(
                        kind.model(index)
                            .map(|m| m.name.clone())
                            .unwrap_or_else(|| format!("{index}")),
                    )
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for m in &kind.models {
                            let text = match &m.category {
                                Some(c) => format!("{}   [{}]", m.name, c),
                                None => m.name.clone(),
                            };
                            ui.selectable_value(&mut sel, m.index, text);
                        }
                    });
                if sel != index {
                    let new_head = sel | (head & 0x40);
                    payload[kind.head_offset] = new_head;
                    sends.push((kind.head_cc, new_head));
                }

                ui.add_space(10.0);
                let mut on = (payload[kind.head_offset] & 0x40) == 0;
                if ui.checkbox(&mut on, "enabled").changed() {
                    let mut new_head = payload[kind.head_offset];
                    if on {
                        new_head &= !0x40;
                    } else {
                        new_head |= 0x40;
                    }
                    payload[kind.head_offset] = new_head;
                    sends.push((kind.head_cc, new_head));
                }
            });

            let active_index = payload[kind.head_offset] & 0x3F;
            let Some(model) = kind.model(active_index) else {
                return;
            };

            ui.add_space(4.0);
            egui::Grid::new(("params", &kind.id))
                .num_columns(3)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    for p in &model.params {
                        ui.label(&p.name);
                        let mut value = payload.get(p.offset).copied().unwrap_or(0);
                        let mut new_value = value;

                        match p.formatter.as_deref().and_then(effects::switch) {
                            Some(sw) => {
                                let current = sw.index_of(value).unwrap_or(0);
                                let mut choice = current;
                                egui::ComboBox::from_id_source(("sw", p.offset))
                                    .selected_text(sw.labels[current])
                                    .width(120.0)
                                    .show_ui(ui, |ui| {
                                        for (i, label) in sw.labels.iter().enumerate() {
                                            ui.selectable_value(&mut choice, i, *label);
                                        }
                                    });
                                if choice != current {
                                    new_value = sw.values[choice];
                                }
                                ui.label("");
                            }
                            None => {
                                ui.add(
                                    egui::Slider::new(&mut new_value, 0..=127)
                                        .show_value(false),
                                );
                                ui.label(p.label(new_value));
                            }
                        }

                        if new_value != value {
                            payload[p.offset] = new_value;
                            value = new_value;
                            if let Some(cc) = p.cc {
                                sends.push((cc, value));
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}

// ---------------------------------------------------------------------------
// app
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Presets,
    Irs,
}

enum Conn {
    Off,
    Connecting,
    On(String),
}

struct App {
    tx: Sender<Cmd>,
    rx: Receiver<Ev>,
    conn: Conn,
    busy: bool,
    status: String,
    error: Option<String>,
    presets: Vec<PresetEntry>,
    irs: Vec<IrEntry>,
    selected: Option<u8>,
    name_buf: String,
    working: Option<Vec<u8>>,
    dirty: bool,
    tab: Tab,
    pending: Option<(String, Cmd)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let (tx, rx) = spawn_worker();
        Self {
            tx,
            rx,
            conn: Conn::Off,
            busy: false,
            status: String::new(),
            error: None,
            presets: Vec::new(),
            irs: Vec::new(),
            selected: None,
            name_buf: String::new(),
            working: None,
            dirty: false,
            tab: Tab::Presets,
            pending: None,
        }
    }

    fn dispatch(&mut self, cmd: Cmd) {
        if self.tx.send(cmd).is_ok() {
            self.busy = true;
        }
    }

    fn fire(&mut self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    fn load_selected(&mut self) {
        let Some(slot) = self.selected else { return };
        if let Some(entry) = self.presets.iter().find(|p| p.slot == slot) {
            self.name_buf = entry.name.clone();
            self.working = Some(entry.payload.clone());
            self.dirty = false;
        }
    }

    fn poll(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                Ev::Connected(name) => {
                    self.conn = Conn::On(name);
                    self.status = "connected".into();
                    self.error = None;
                    self.busy = true;
                }
                Ev::Status(s) => {
                    self.status = s;
                    self.busy = false;
                }
                Ev::Error(e) => {
                    self.error = Some(e);
                    self.busy = false;
                }
                Ev::Presets(list) => {
                    self.presets = list;
                    if self.selected.is_none() {
                        self.selected = self.presets.first().map(|p| p.slot);
                    }
                    self.load_selected();
                }
                Ev::Irs(list) => self.irs = list,
                Ev::Loaded(payload) => {
                    self.name_buf = preset::name_of(&payload);
                    self.working = Some(payload);
                    self.dirty = true;
                }
                Ev::Saved(slot, payload) => {
                    if let Some(entry) = self.presets.iter_mut().find(|p| p.slot == slot) {
                        entry.name = preset::name_of(&payload);
                        entry.master = payload.get(preset::MASTER_OFF).copied().unwrap_or(0);
                        entry.payload = payload;
                    }
                    self.dirty = false;
                }
            }
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("NUX Mighty Plug Pro");
                ui.separator();
                match &self.conn {
                    Conn::On(name) => {
                        ui.colored_label(
                            egui::Color32::from_rgb(120, 200, 120),
                            format!("connected: {name}"),
                        );
                    }
                    Conn::Connecting => {
                        ui.colored_label(egui::Color32::YELLOW, "connecting...");
                    }
                    Conn::Off => {
                        ui.colored_label(egui::Color32::GRAY, "not connected");
                    }
                }
                ui.separator();
                let connected = matches!(self.conn, Conn::On(_));
                if ui
                    .add_enabled(!self.busy && !connected, egui::Button::new("Connect"))
                    .clicked()
                {
                    self.conn = Conn::Connecting;
                    self.dispatch(Cmd::Connect);
                }
                if ui
                    .add_enabled(!self.busy && connected, egui::Button::new("Refresh"))
                    .clicked()
                {
                    self.dispatch(Cmd::Refresh);
                }
                if ui
                    .add_enabled(!self.busy && connected, egui::Button::new("Backup..."))
                    .clicked()
                {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("JSON", &["json"])
                        .set_file_name("nux-presets.json")
                        .save_file()
                    {
                        self.dispatch(Cmd::Backup(path));
                    }
                }
                if self.busy {
                    ui.separator();
                    ui.spinner();
                }
            });
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Presets, "Presets");
                ui.selectable_value(&mut self.tab, Tab::Irs, "IR slots");
            });
            ui.add_space(4.0);
        });
    }

    fn bottom_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("bottom").show(ctx, |ui| {
            ui.add_space(2.0);
            if let Some(err) = &self.error {
                ui.colored_label(egui::Color32::from_rgb(230, 120, 120), err);
            } else {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::GRAY, &self.status);
                    if self.dirty {
                        ui.colored_label(
                            egui::Color32::from_rgb(230, 180, 120),
                            "unsaved changes",
                        );
                    }
                });
            }
            ui.add_space(2.0);
        });
    }

    fn preset_list(&mut self, ctx: &egui::Context) {
        let selected = self.selected;
        let presets = self.presets.clone();
        let mut pick = None;
        egui::SidePanel::left("preset-list")
            .resizable(false)
            .exact_width(240.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                ui.label(egui::RichText::new("PATCHES").small().weak());
                ui.add_space(4.0);
                for p in &presets {
                    let name = if p.name.is_empty() {
                        "(unnamed)"
                    } else {
                        p.name.as_str()
                    };
                    let label = format!("{}   {}", p.slot + 1, name);
                    if ui.selectable_label(selected == Some(p.slot), label).clicked() {
                        pick = Some(p.slot);
                    }
                }
            });
        if let Some(slot) = pick {
            if self.dirty {
                self.status = "discarded unsaved edits".into();
            }
            self.selected = Some(slot);
            self.load_selected();
        }
    }

    fn preset_detail(&mut self, ctx: &egui::Context) {
        let Some(slot) = self.selected else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| ui.label("Choose a preset"));
            });
            return;
        };
        let Some(mut payload) = self.working.clone() else {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| ui.label("Choose a preset"));
            });
            return;
        };

        // The name field is the source of truth while it is on screen.
        preset::set_name(&mut payload, &self.name_buf);

        let mut sends: Vec<(u8, u8)> = Vec::new();
        let mut save = false;
        let mut audition = false;
        let mut reload = false;
        let mut load_file = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading(format!("Slot {}", slot + 1));
                if self.dirty {
                    ui.colored_label(egui::Color32::from_rgb(230, 180, 120), "*");
                }
                ui.add_space(10.0);
                ui.label("Name");
                ui.add(
                    egui::TextEdit::singleline(&mut self.name_buf)
                        .desired_width(190.0)
                        .char_limit(16),
                );
                ui.add_space(6.0);
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Save to flash"))
                    .on_hover_text("Write this patch (including its name) to the slot.")
                    .clicked()
                {
                    save = true;
                }
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Load into live"))
                    .on_hover_text("Replay every parameter into the live buffer so you can hear it.")
                    .clicked()
                {
                    audition = true;
                }
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Reload"))
                    .on_hover_text("Discard edits and re-read this slot from flash.")
                    .clicked()
                {
                    reload = true;
                }
                if ui
                    .add_enabled(!self.busy, egui::Button::new("Load file..."))
                    .clicked()
                {
                    load_file = true;
                }
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label("Patch level");
                let mut level = payload[preset::MASTER_OFF];
                if ui
                    .add(
                        egui::Slider::new(&mut level, 0..=127)
                            .show_value(false),
                    )
                    .changed()
                {
                    payload[preset::MASTER_OFF] = level;
                    sends.push((73, level));
                }
                ui.label(format!("{level}%"));
                ui.add_space(14.0);
                ui.label(format!(
                    "Chain {}",
                    protocol::hex(preset::order_slice(&payload))
                ));
            });

            ui.add_space(4.0);
            ui.separator();
            ui.label(
                egui::RichText::new(
                    "Parameter changes go to the live buffer immediately. Press Load into live to push the whole patch.",
                )
                .small()
                .weak(),
            );
            ui.add_space(4.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                for kind in effects::catalog().kinds.iter().filter(|k| k.id != "wah") {
                    block_ui(ui, kind, &mut payload, &mut sends);
                }
            });
        });

        let stored = self
            .presets
            .iter()
            .find(|p| p.slot == slot)
            .map(|p| p.payload.clone());
        self.dirty = stored.as_deref() != Some(payload.as_slice());
        self.working = Some(payload.clone());

        for (cc, value) in sends {
            self.fire(Cmd::Cc(cc, value));
        }
        if audition {
            self.dispatch(Cmd::ApplyPayload(payload.clone()));
        }
        if save {
            self.pending = Some((
                format!("Write this patch to slot {}?", slot + 1),
                Cmd::SavePayload(slot, payload.clone()),
            ));
        }
        if reload {
            self.dispatch(Cmd::Refresh);
        }
        if load_file {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("JSON", &["json"])
                .pick_file()
            {
                self.dispatch(Cmd::LoadFile(path));
            }
        }
    }

    fn ir_panel(&mut self, ctx: &egui::Context) {
        let mut pending: Option<(String, Cmd)> = None;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Uploading replaces the slot permanently: this firmware exposes no IR read-back.",
                )
                .color(egui::Color32::from_rgb(230, 180, 120)),
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("irs")
                    .num_columns(4)
                    .spacing([18.0, 4.0])
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("slot").small().weak());
                        ui.label(egui::RichText::new("name").small().weak());
                        ui.label(egui::RichText::new("state").small().weak());
                        ui.label("");
                        ui.end_row();
                        for entry in &self.irs {
                            ui.label(format!("{}", entry.index + 1));
                            let text = if entry.name.is_empty() {
                                "(undecoded)".to_string()
                            } else {
                                entry.name.clone()
                            };
                            ui.label(text);
                            if entry.occupied {
                                ui.colored_label(egui::Color32::GRAY, "in use");
                            } else {
                                ui.colored_label(egui::Color32::from_rgb(120, 200, 120), "empty");
                            }
                            if ui
                                .add_enabled(
                                    !self.busy && entry.occupied,
                                    egui::Button::new("Upload WAV..."),
                                )
                                .clicked()
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("WAV", &["wav"])
                                    .pick_file()
                                {
                                    pending = Some((
                                        format!(
                                            "Upload to IR slot {}?\nThe stored IR cannot be read back or restored.",
                                            entry.index + 1
                                        ),
                                        Cmd::UploadIr(path, entry.index),
                                    ));
                                }
                            }
                            ui.end_row();
                        }
                    });
                if self.irs.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("connect and refresh to list the 20 user slots").weak(),
                    );
                }
            });
        });
        if let Some(p) = pending {
            self.pending = Some(p);
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some((message, cmd)) = self.pending.take() else {
            return;
        };
        let mut go = false;
        let mut cancel = false;
        egui::Window::new("Confirm")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(message.clone());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if ui.button("Continue").clicked() {
                        go = true;
                    }
                });
            });
        if go {
            self.dispatch(cmd);
        } else if !cancel {
            self.pending = Some((message, cmd));
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.top_bar(ctx);
        self.bottom_bar(ctx);
        match self.tab {
            Tab::Presets => {
                self.preset_list(ctx);
                self.preset_detail(ctx);
            }
            Tab::Irs => self.ir_panel(ctx),
        }
        self.confirm_dialog(ctx);
        ctx.request_repaint_after(Duration::from_millis(120));
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 780.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("NUX Mighty Plug Pro"),
        ..Default::default()
    };
    eframe::run_native(
        "nux-mpp-gui",
        options,
        Box::new(|cc| Box::new(App::new(cc))),
    )
}
