//! UniFFI surface for the Android app.
//!
//! The Kotlin side owns the USB Host HID connection (Android's `UsbManager`)
//! and calls into this module for every frame it sends to the amp and every
//! report it receives. All the protocol knowledge — frame construction,
//! report parsing, dump assembly, preset handling, model names, direct-control
//! magic values — lives here in Rust and is shared with the desktop editor.
//!
//! The desktop `transport` module (hidapi) is not exposed: Android has no
//! hidapi, and the Kotlin `UsbDeviceConnection` is the transport instead.

use std::sync::{Arc, Mutex};

use crate::models;
use crate::params;
use crate::pitch;
use crate::protocol::{self, Dump, Kind, Message, Preset, PresetInfo, REPORT_SIZE};

// ---------------------------------------------------------------------------
// frame construction (host -> amp)
// ---------------------------------------------------------------------------

/// First message sent after opening the HID interface.
#[uniffi::export]
pub fn handshake_step1() -> Vec<u8> {
    protocol::handshake_step1().to_vec()
}

/// Second message; selects the SCX2 command dialect.
#[uniffi::export]
pub fn handshake_step2() -> Vec<u8> {
    protocol::handshake_step2().to_vec()
}

/// Ask the amp for a full parameter dump.
#[uniffi::export]
pub fn request_dump() -> Vec<u8> {
    protocol::request_dump().to_vec()
}

/// The execute frame, sent after a model/preset block write.
#[uniffi::export]
pub fn execute_model_change() -> Vec<u8> {
    protocol::execute_model_change().to_vec()
}

/// FUSE's fast bypass frame for one effect block.
#[uniffi::export]
pub fn bypass(kind: u8, slot: u8, bypassed: bool) -> Vec<u8> {
    let kind = Kind::from_code(kind);
    protocol::bypass(kind, slot, bypassed).to_vec()
}

/// FUSE's save-preset frame: store the live buffer into a slot.
#[uniffi::export]
pub fn save_preset(bank: u8, index: u8, name: String) -> Vec<u8> {
    protocol::save_preset(bank, index, &name).to_vec()
}

/// Build a name block for a stored slot.
#[uniffi::export]
pub fn name_change(bank: u8, index: u8, name: String) -> Vec<u8> {
    protocol::name_change(bank, index, &name).to_vec()
}

/// Turn an amp report into a host report, keeping the payload.
#[uniffi::export]
pub fn as_host_frame(raw: Vec<u8>, direction: u8) -> Vec<u8> {
    let mut buf = [0u8; REPORT_SIZE];
    let n = raw.len().min(REPORT_SIZE);
    buf[..n].copy_from_slice(&raw[..n]);
    protocol::as_host_frame(&buf, direction).to_vec()
}

/// Direct-control frame for one amp parameter (Mustang numbering).
#[uniffi::export]
pub fn direct_control(model: u16, index: u8, selector: u8, value: u8) -> Vec<u8> {
    let magic = params::magic(value);
    params::direct_control(model, index, selector, magic).to_vec()
}

/// Direct-control frame from a raw 0..255 block value.
///
/// The editor stores parameters as bytes. `params::magic_from_byte` is the
/// same mapping the desktop worker uses, so a slider round-trips exactly.
#[uniffi::export]
pub fn direct_control_byte(model: u16, index: u8, selector: u8, value: u8) -> Vec<u8> {
    params::direct_control(model, index, selector, params::magic_from_byte(value)).to_vec()
}

/// The 16-bit magic value for a 0..127 parameter value.
#[uniffi::export]
pub fn magic_value(value: u8) -> u16 {
    params::magic(value)
}

/// Every voice the SCX2 front panel can select.
#[uniffi::export]
pub fn voices() -> Vec<Voice> {
    models::voices()
        .map(|(index, model, name)| Voice {
            index,
            model,
            name: name.to_string(),
        })
        .collect()
}

/// The DSP model id selected by a voice index (0 when unknown).
#[uniffi::export]
pub fn voice_model_id(index: u8) -> u16 {
    models::voice_model_id(index)
}

/// One cabinet/speaker model FUSE can put behind a voice.
#[derive(uniffi::Record)]
pub struct Cabinet {
    pub id: u8,
    pub name: String,
}

/// Every cabinet model the amp block can select.
#[uniffi::export]
pub fn cabinets() -> Vec<Cabinet> {
    models::CABINET_MODELS
        .iter()
        .map(|(id, name)| Cabinet {
            id: *id,
            name: (*name).to_string(),
        })
        .collect()
}

/// The voice index that selects a DSP model id, if this amp knows it.
#[uniffi::export]
pub fn voice_index(model: u16) -> Option<u8> {
    models::voice_index(model)
}

/// The live-buffer offset that backs a direct-control parameter index.
#[uniffi::export]
pub fn param_offset(index: u8) -> Option<u32> {
    params::offset_for_index(index).map(|offset| offset as u32)
}

// ---------------------------------------------------------------------------
// tuner
// ---------------------------------------------------------------------------
//
// The SCX2 (USB PID 0x000e) has no amp-side tuner: openfuse's device profile
// marks the tuner unavailable for that PID, and the amp never answers the
// `0a`/`0b` frames FUSE uses on the Mustang. Like the desktop editor, the
// phone tunes from the amp's USB audio output instead, with the phone or
// headset microphone as a fallback. Kotlin records the PCM; the pitch
// estimate stays here so both apps read the same notes.

/// Samples in one analysis window at this rate.
#[uniffi::export]
pub fn pitch_window(sample_rate: f32) -> u32 {
    pitch::window_len(sample_rate).min(u32::MAX as usize) as u32
}

/// The desktop tuner's streaming tracker, driven from Kotlin.
///
/// Keeping one tracker for the whole session is what makes the six-string row
/// possible: each string's cents come from the phase advance between two
/// consecutive windows, so a stateless call cannot produce them.
#[derive(uniffi::Object)]
pub struct PitchAnalyzer {
    inner: Mutex<pitch::PitchTracker>,
}

#[uniffi::export]
impl PitchAnalyzer {
    #[uniffi::constructor]
    pub fn new(sample_rate: f32) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(pitch::PitchTracker::new(sample_rate)),
        })
    }

    /// Feed mono samples. Returns a reading when a full window is ready.
    pub fn push(&self, samples: Vec<f32>) -> Option<PitchAnalysis> {
        let mut tracker = self.inner.lock().expect("pitch mutex");
        let mut last = None;
        for sample in samples {
            if let Some(analysis) = tracker.push(sample) {
                last = Some(PitchAnalysis::from(analysis));
            }
        }
        last
    }

    pub fn reset(&self) {
        // The tracker has no reset; a fresh one is cheap next to the audio
        // stream and drops any string phase from the previous session.
        let mut tracker = self.inner.lock().expect("pitch mutex");
        let sample_rate = tracker.sample_rate();
        *tracker = pitch::PitchTracker::new(sample_rate);
    }
}

// ---------------------------------------------------------------------------
// report parsing (amp -> host)
// ---------------------------------------------------------------------------

/// Parse one 64-byte report into a decoded message, if it is a state frame.
#[uniffi::export]
pub fn parse_report(raw: Vec<u8>) -> Option<Report> {
    let message = Message::parse(&raw)?;
    Some(Report::from_message(&message))
}

/// Whether a report is the end-of-dump acknowledgement.
#[uniffi::export]
pub fn is_end_of_dump(raw: Vec<u8>) -> bool {
    raw.starts_with(&protocol::END_OF_DUMP)
}

/// Classify a report that is not part of the dump's block stream.
#[uniffi::export]
pub fn classify_notice(raw: Vec<u8>) -> Option<Notice> {
    let mut buf = [0u8; REPORT_SIZE];
    let n = raw.len().min(REPORT_SIZE);
    buf[..n].copy_from_slice(&raw[..n]);
    protocol::classify(&buf).map(Notice::from)
}

/// The firmware build banner from a handshake report, if present.
#[uniffi::export]
pub fn boot_banner(raw: Vec<u8>) -> Option<String> {
    protocol::boot_banner(&raw)
}

// ---------------------------------------------------------------------------
// dump assembly
// ---------------------------------------------------------------------------

/// Feed one raw report into a dump. Returns true if the dump is complete.
#[uniffi::export]
pub fn dump_add(dump: Arc<DumpHandle>, raw: Vec<u8>) -> bool {
    let mut inner = dump.inner.lock().expect("dump mutex");
    inner.add_raw(&raw);
    inner.ended
}

/// Whether the dump has received its end-of-dump marker.
#[uniffi::export]
pub fn dump_ended(dump: Arc<DumpHandle>) -> bool {
    dump.inner.lock().expect("dump mutex").ended
}

/// The presets in the dump, keyed by bank and index.
#[uniffi::export]
pub fn dump_presets(dump: Arc<DumpHandle>) -> Vec<PresetView> {
    dump.inner
        .lock()
        .expect("dump mutex")
        .presets()
        .map(PresetView::from_preset)
        .collect()
}

/// The live buffer preset, if the dump carries one.
#[uniffi::export]
pub fn dump_live(dump: Arc<DumpHandle>) -> Option<PresetView> {
    dump.inner
        .lock()
        .expect("dump mutex")
        .live()
        .map(PresetView::from_preset)
}

/// What recalling a stored preset into the live buffer writes.
///
/// The phone has no host recall message, so a preset switch copies the slot's
/// blocks into the live buffer (retargeted to bank 0) and sends them, exactly
/// as the desktop editor's `load_preset` does. Only the blocks the slot
/// actually carries are copied: an amp slot reports its amp and stomp blocks
/// but keeps its mod, delay and reverb to itself, and those must not be cleared.
#[derive(uniffi::Record)]
pub struct RecallView {
    pub name: String,
    pub blocks: Vec<BlockView>,
    /// True when the slot reported no mod/delay/reverb, so the live effects stay.
    pub keeps_effects: bool,
}

/// The blocks a preset switch copies into the live buffer, if the slot has any.
#[uniffi::export]
pub fn preset_recall(dump: Arc<DumpHandle>, bank: u8, index: u8) -> Option<RecallView> {
    let dump = dump.inner.lock().expect("dump mutex");
    let preset = dump.get(bank, index)?;
    let mut blocks = Vec::new();
    for kind in [Kind::Amp, Kind::Stomp, Kind::Mod, Kind::Delay, Kind::Reverb] {
        let Some(message) = preset.block(kind) else {
            continue;
        };
        let bytes = protocol::retarget(message.as_bytes(), protocol::BANK_LIVE, 0);
        let Some(copied) = Message::from_bytes(bytes) else {
            continue;
        };
        blocks.push(BlockView::from_message(kind.code(), &copied));
    }
    if blocks.is_empty() {
        return None;
    }
    let keeps_effects = preset.block(Kind::Mod).is_none()
        && preset.block(Kind::Delay).is_none()
        && preset.block(Kind::Reverb).is_none();
    Some(RecallView {
        name: preset.name.clone(),
        blocks,
        keeps_effects,
    })
}

/// Serialize the dump to the JSON backup format.
#[uniffi::export]
pub fn dump_to_json(dump: Arc<DumpHandle>) -> String {
    serde_json::to_string(&dump.inner.lock().expect("dump mutex").to_json()).unwrap_or_default()
}

/// Rebuild a dump from a JSON backup.
#[uniffi::export]
pub fn dump_from_json(text: String) -> Result<Arc<DumpHandle>, Scx2Error> {
    Dump::from_json(&text)
        .map(|inner| Arc::new(DumpHandle { inner: Mutex::new(inner) }))
        .map_err(|e| Scx2Error::Message(e.to_string()))
}

// ---------------------------------------------------------------------------
// model names
// ---------------------------------------------------------------------------

/// The human-readable name for a DSP model id, if known.
#[uniffi::export]
pub fn model_name(kind: u8, model: u16) -> Option<String> {
    let kind = Kind::from_code(kind);
    models::model_name(kind, model).map(str::to_string)
}

/// The cabinet name for a cabinet id.
#[uniffi::export]
pub fn cabinet_name(id: u8) -> Option<String> {
    models::cabinet_name(id).map(str::to_string)
}

/// The parameter label for a direct-control index.
#[uniffi::export]
pub fn param_label(index: u8) -> String {
    params::label(index).to_string()
}

/// One model an effect kind can load.
#[derive(uniffi::Record)]
pub struct EffectModel {
    /// DSP model id written to block offsets 16..18. Zero is "None".
    pub id: u16,
    pub name: String,
    /// True when the model appears in the bundled SCX2 capture.
    pub observed: bool,
}

/// Every model an effect kind can load, including `(0, "None")`.
#[uniffi::export]
pub fn effect_models(kind: u8) -> Vec<EffectModel> {
    let kind = Kind::from_code(kind);
    models::table(kind)
        .unwrap_or_default()
        .iter()
        .map(|(id, name)| EffectModel {
            id: *id,
            name: (*name).to_string(),
            observed: models::observed(kind, *id),
        })
        .collect()
}

/// FUSE's parameter labels for an effect model, in block-offset order from 32.
///
/// Unused slots are empty strings, exactly like the desktop editor.
#[uniffi::export]
pub fn effect_param_labels(kind: u8, model: u16) -> Vec<String> {
    models::effect_params(Kind::from_code(kind), model)
        .iter()
        .map(|label| (*label).to_string())
        .collect()
}

/// How many named controls an effect model exposes.
#[uniffi::export]
pub fn effect_knob_count(kind: u8, model: u16) -> u32 {
    models::effect_knobs(Kind::from_code(kind), model) as u32
}

/// Factory default parameter bytes (block offsets 32..63) for an effect model.
#[uniffi::export]
pub fn effect_default_params(kind: u8, model: u16) -> Vec<u8> {
    models::default_params(Kind::from_code(kind), model)
        .map(|params| params.to_vec())
        .unwrap_or_default()
}

/// Load a model into a raw effect block and return the updated 64-byte frame.
///
/// An empty (or missing) block starts with the amp's default header and slot, so
/// a preset that never carried the block can still load an effect. The new
/// model gets its own factory defaults; `model == 0` clears the slot. This is
/// the same [`Preset::load_model`] path the desktop model picker uses.
#[uniffi::export]
pub fn effect_block(kind: u8, model: u16, raw: Vec<u8>) -> Vec<u8> {
    let kind = Kind::from_code(kind);
    let mut preset = Preset::new(protocol::BANK_LIVE, 0);
    let mut bytes = [0u8; REPORT_SIZE];
    let n = raw.len().min(REPORT_SIZE);
    bytes[..n].copy_from_slice(&raw[..n]);
    if let Some(message) = Message::from_bytes(bytes) {
        preset.add(message);
    }
    if !preset.load_model(kind, model) {
        return Vec::new();
    }
    preset
        .block(kind)
        .map(|block| block.as_bytes().to_vec())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// FUSE preset files
// ---------------------------------------------------------------------------

/// Parse a `.fuse` XML document into a single-preset dump.
#[uniffi::export]
pub fn fuse_parse(text: String) -> Result<Arc<DumpHandle>, Scx2Error> {
    crate::fuse::parse(&text)
        .map(Dump::single)
        .map(|inner| Arc::new(DumpHandle { inner: Mutex::new(inner) }))
        .map_err(|e| Scx2Error::Message(format!("{e:#}")))
}

/// Export one preset from a dump as a `.fuse` document.
#[uniffi::export]
pub fn fuse_export(dump: Arc<DumpHandle>, bank: u8, index: u8) -> Result<String, Scx2Error> {
    let inner = dump.inner.lock().expect("dump mutex");
    let preset = inner
        .get(bank, index)
        .ok_or_else(|| Scx2Error::Message(format!("no preset {bank}:{index}")))?;
    crate::fuse::export(preset).map_err(|e| Scx2Error::Message(format!("{e:#}")))
}

// ---------------------------------------------------------------------------
// types exposed to Kotlin
// ---------------------------------------------------------------------------

/// Errors from parsing a backup or a `.fuse` file.
#[derive(Debug, uniffi::Error)]
pub enum Scx2Error {
    Message(String),
}

impl std::fmt::Display for Scx2Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Scx2Error::Message(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Scx2Error {}

/// A decoded 64-byte state report.
#[derive(uniffi::Record)]
pub struct Report {
    pub kind: u8,
    pub kind_label: String,
    pub bank: u8,
    pub index: u8,
    pub flag: u8,
    pub model: Option<u16>,
    pub slot: Option<u8>,
    pub name: String,
    pub params: Vec<u8>,
    pub raw: Vec<u8>,
}

impl Report {
    fn from_message(message: &Message) -> Self {
        let kind = message.kind();
        Report {
            kind: kind.code(),
            kind_label: kind.label().to_string(),
            bank: message.bank(),
            index: message.index(),
            flag: message.flag(),
            model: message.model(),
            slot: message.slot(),
            name: message.name(),
            params: message.params().to_vec(),
            raw: message.as_bytes().to_vec(),
        }
    }
}

/// A non-dump report: knob moves, acknowledgements, state changes.
#[derive(uniffi::Record)]
pub struct Notice {
    pub kind: String,
    pub model: Option<u16>,
    pub index: Option<u8>,
    pub value: Option<u8>,
    pub status: Option<u8>,
}

impl Notice {
    fn from(notice: protocol::Notice) -> Self {
        match notice {
            protocol::Notice::AmpParam { model, index, value } => Notice {
                kind: "amp_param".into(),
                model: Some(model),
                index: Some(index),
                value: Some(value),
                status: None,
            },
            protocol::Notice::EffectParam {
                module,
                model,
                index,
                value,
            } => Notice {
                kind: "effect_param".into(),
                model: Some(model),
                index: Some(index),
                value: Some(value),
                status: Some(module),
            },
            protocol::Notice::KnobPosition { index, position } => Notice {
                kind: "knob".into(),
                model: None,
                index: Some(index),
                value: Some(position),
                status: None,
            },
            protocol::Notice::Summary => Notice {
                kind: "summary".into(),
                model: None,
                index: None,
                value: None,
                status: None,
            },
            protocol::Notice::Ack { status } => Notice {
                kind: "ack".into(),
                model: None,
                index: None,
                value: None,
                status: Some(status),
            },
            protocol::Notice::StateChanged => Notice {
                kind: "state_changed".into(),
                model: None,
                index: None,
                value: None,
                status: None,
            },
        }
    }
}

/// One selectable amp voice.
#[derive(uniffi::Record)]
pub struct Voice {
    /// Front-panel voice index written to block offsets 44..46.
    pub index: u8,
    /// DSP model id written to the amp block.
    pub model: u16,
    /// Human-readable model name.
    pub name: String,
}

/// One pitch estimate for the tuner readout.
#[derive(uniffi::Record)]
pub struct PitchReading {
    /// Note name without the octave, e.g. "E".
    pub note: String,
    /// Scientific octave, e.g. 2 for the low E.
    pub octave: i32,
    /// Negative is flat, positive sharp.
    pub cents: f32,
    pub frequency: f32,
    /// RMS that produced the estimate, for the signal meter.
    pub level: f32,
}

/// One open string in the polyphonic row.
#[derive(uniffi::Record)]
pub struct StringPitch {
    /// Standard tuning name, e.g. "E2".
    pub name: String,
    /// False when the string is not part of what is sounding.
    pub active: bool,
    /// Negative is flat, positive sharp.
    pub cents: f32,
    pub level: f32,
}

/// One analysis window: the big note plus all six strings.
#[derive(uniffi::Record)]
pub struct PitchAnalysis {
    pub reading: Option<PitchReading>,
    pub strings: Vec<StringPitch>,
    /// RMS of the window. Present even when no note was found, so the level
    /// meter keeps moving instead of falling to zero between notes.
    pub level: f32,
}

impl From<pitch::Analysis> for PitchAnalysis {
    fn from(analysis: pitch::Analysis) -> Self {
        let level = analysis.reading.level;
        let reading = analysis.reading.frequency.and_then(|frequency| {
            pitch::note_for(frequency).map(|note| PitchReading {
                note: note.name.to_string(),
                octave: note.octave,
                cents: note.cents,
                frequency,
                level: analysis.reading.level,
            })
        });
        let strings = pitch::STRINGS
            .iter()
            .zip(analysis.strings.iter())
            .map(|((name, _), string)| StringPitch {
                name: (*name).to_string(),
                active: string.active,
                cents: string.cents,
                level: string.level,
            })
            .collect();
        PitchAnalysis {
            reading,
            strings,
            level,
        }
    }
}

/// A preset as the Kotlin UI sees it.
#[derive(uniffi::Record)]
pub struct PresetView {
    pub bank: u8,
    pub index: u8,
    pub name: String,
    pub blocks: Vec<BlockView>,
    pub info: PresetInfoView,
}

impl PresetView {
    fn from_preset(preset: &Preset) -> Self {
        let blocks = preset
            .blocks
            .iter()
            .map(|(code, message)| BlockView::from_message(*code, message))
            .collect();
        PresetView {
            bank: preset.bank,
            index: preset.index,
            name: preset.name.clone(),
            blocks,
            info: PresetInfoView::from_info(&preset.info),
        }
    }
}

/// One block of a preset.
#[derive(uniffi::Record)]
pub struct BlockView {
    pub kind: u8,
    pub kind_label: String,
    pub model: Option<u16>,
    pub model_name: Option<String>,
    pub slot: Option<u8>,
    pub bypassed: bool,
    pub params: Vec<u8>,
    pub raw: Vec<u8>,
}

impl BlockView {
    fn from_message(code: u8, message: &Message) -> Self {
        let kind = Kind::from_code(code);
        let model = message.model();
        let model_name = model.and_then(|m| models::model_name(kind, m).map(str::to_string));
        BlockView {
            kind: code,
            kind_label: kind.label().to_string(),
            model,
            model_name,
            slot: message.slot(),
            bypassed: message.byte(22) != 0,
            params: message.params().to_vec(),
            raw: message.as_bytes().to_vec(),
        }
    }
}

/// Library metadata for a preset.
#[derive(uniffi::Record)]
pub struct PresetInfoView {
    pub description: String,
    pub tags: Vec<String>,
    pub genre: String,
    pub sub_genres: Vec<String>,
    pub author: String,
    pub rating: u8,
    pub comments: String,
}

impl PresetInfoView {
    fn from_info(info: &PresetInfo) -> Self {
        PresetInfoView {
            description: info.description.clone(),
            tags: info.tags.clone(),
            genre: info.genre.clone(),
            sub_genres: info.sub_genres.iter().filter(|s| !s.is_empty()).cloned().collect(),
            author: info.author.clone(),
            rating: info.rating,
            comments: info.comments.clone(),
        }
    }
}

/// A handle to a dump being assembled from reports.
#[derive(uniffi::Object)]
pub struct DumpHandle {
    inner: Mutex<Dump>,
}

// ---------------------------------------------------------------------------
// FFI entry points the Kotlin side calls directly
// ---------------------------------------------------------------------------

/// Create a new empty dump.
#[uniffi::export]
pub fn new_dump() -> Arc<DumpHandle> {
    Arc::new(DumpHandle { inner: Mutex::new(Dump::new()) })
}

/// The bank label for a bank byte.
#[uniffi::export]
pub fn bank_label(bank: u8) -> String {
    protocol::bank_label(bank).to_string()
}

/// The kind label for a kind code.
#[uniffi::export]
pub fn kind_label(code: u8) -> String {
    Kind::from_code(code).label().to_string()
}

/// The block kinds a preset bank stores.
#[uniffi::export]
pub fn bank_kinds(bank: u8) -> Vec<u8> {
    protocol::bank_kinds(bank).iter().map(|k| k.code()).collect()
}

/// The USB gain offset inside the live misc block.
#[uniffi::export]
pub fn usb_gain_offset() -> u32 {
    protocol::USB_GAIN_OFFSET as u32
}

/// The report size in bytes.
#[uniffi::export]
pub fn report_size() -> u32 {
    REPORT_SIZE as u32
}

/// The vendor and product ids of the amp.
#[uniffi::export]
pub fn vendor_id() -> u16 {
    protocol::VENDOR_ID
}

#[uniffi::export]
pub fn product_id() -> u16 {
    protocol::PRODUCT_ID
}

/// The boot-mode product id (firmware update).
#[uniffi::export]
pub fn boot_product_id() -> u16 {
    0x0006
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_a_model_uses_the_same_defaults_as_the_desktop_editor() {
        let block = effect_block(Kind::Stomp.code(), 0x003c, Vec::new());
        assert_eq!(block.len(), REPORT_SIZE);
        assert_eq!(&block[16..18], &[0x3c, 0x00]);
        assert_eq!(&block[32..37], &[0x80; 5]);
        assert_eq!(block[18], 3, "an empty stomp block gets the default slot");
    }

    #[test]
    fn clearing_a_model_zeroes_the_parameters_and_keeps_the_frame() {
        let loaded = effect_block(Kind::Reverb.code(), 0x000b, Vec::new());
        let cleared = effect_block(Kind::Reverb.code(), 0, loaded);
        assert_eq!(cleared.len(), REPORT_SIZE);
        assert_eq!(&cleared[16..18], &[0, 0]);
        assert!(cleared[32..].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn an_existing_block_keeps_its_slot_when_the_model_changes() {
        let mut raw = [0u8; REPORT_SIZE];
        raw[0] = protocol::FRAME_MARKER;
        raw[1] = protocol::AMP_TO_HOST;
        raw[2] = Kind::Delay.code();
        raw[18] = 4;
        let block = effect_block(Kind::Delay.code(), 0x0016, raw.to_vec());
        assert_eq!(block[18], 4);
        assert_eq!(&block[16..18], &[0x16, 0x00]);
        assert_eq!(&block[32..34], &[0xff, 0x80]);
    }

    #[test]
    fn every_effect_table_starts_with_none() {
        for kind in [Kind::Stomp, Kind::Mod, Kind::Delay, Kind::Reverb] {
            let models = effect_models(kind.code());
            assert!(!models.is_empty(), "{kind:?} has a model table");
            assert_eq!(models[0].id, 0);
            assert_eq!(models[0].name, "None");
        }
    }

    fn block(kind: Kind, bank: u8, index: u8, model: u16) -> Message {
        let mut raw = [0u8; REPORT_SIZE];
        raw[0] = protocol::FRAME_MARKER;
        raw[1] = protocol::AMP_TO_HOST;
        raw[2] = kind.code();
        raw[3] = bank;
        raw[4] = index;
        raw[6] = 1;
        raw[16] = (model & 0xFF) as u8;
        raw[17] = (model >> 8) as u8;
        raw[18] = 1;
        Message::from_bytes(raw).expect("a valid block")
    }

    fn handle(preset: Preset) -> Arc<DumpHandle> {
        let mut dump = Dump::new();
        dump.insert(preset);
        Arc::new(DumpHandle {
            inner: Mutex::new(dump),
        })
    }

    #[test]
    fn recalling_an_fx_preset_copies_the_effects_to_the_live_buffer() {
        let mut preset = Preset::new(protocol::BANK_FX, 3);
        preset.name = "Wash".into();
        preset.add(block(Kind::Mod, protocol::BANK_FX, 3, 0x0010));
        preset.add(block(Kind::Reverb, protocol::BANK_FX, 3, 0x000b));

        let recall = preset_recall(handle(preset), protocol::BANK_FX, 3).expect("a recall");

        assert_eq!(recall.name, "Wash");
        assert!(!recall.keeps_effects, "an FX slot reports its effects");
        assert_eq!(recall.blocks.len(), 2);
        for copied in &recall.blocks {
            assert_eq!(
                copied.raw[3],
                protocol::BANK_LIVE,
                "retargeted to the live bank"
            );
            assert_eq!(copied.raw[4], 0, "retargeted to live slot 0");
        }

        // Applying the recall to a live preset is what the phone does.
        let mut live = Preset::new(protocol::BANK_LIVE, 0);
        for copied in &recall.blocks {
            let bytes: [u8; REPORT_SIZE] = copied.raw.clone().try_into().expect("a full block");
            live.add(Message::from_bytes(bytes).expect("a valid block"));
        }
        assert_eq!(
            live.block(Kind::Mod).and_then(|block| block.model()),
            Some(0x0010)
        );
        assert_eq!(
            live.block(Kind::Reverb).and_then(|block| block.model()),
            Some(0x000b)
        );
    }

    #[test]
    fn recalling_an_amp_preset_leaves_the_effects_alone() {
        let mut preset = Preset::new(protocol::BANK_AMP, 2);
        preset.name = "Crunch".into();
        preset.add(block(Kind::Amp, protocol::BANK_AMP, 2, 0x0001));
        preset.add(block(Kind::Stomp, protocol::BANK_AMP, 2, 0x003c));

        let recall = preset_recall(handle(preset), protocol::BANK_AMP, 2).expect("a recall");

        assert!(
            recall.keeps_effects,
            "an amp slot keeps its effects to itself"
        );
        assert_eq!(recall.blocks.len(), 2);
    }

    #[test]
    fn recalling_an_empty_slot_has_nothing_to_write() {
        let empty = Preset::new(protocol::BANK_AMP, 7);
        assert!(preset_recall(handle(empty), protocol::BANK_AMP, 7).is_none());
        assert!(
            preset_recall(handle(Preset::new(protocol::BANK_AMP, 7)), protocol::BANK_AMP, 8)
                .is_none()
        );
    }

    #[test]
    fn a_window_without_a_note_still_reports_its_level() {
        let analysis = pitch::Analysis {
            reading: pitch::Reading {
                frequency: None,
                level: 0.25,
            },
            strings: [pitch::StringReading::default(); 6],
        };
        let view = PitchAnalysis::from(analysis);
        assert!(view.reading.is_none(), "silence has no note");
        assert!((view.level - 0.25).abs() < f32::EPSILON, "the meter keeps its level");
    }

    #[test]
    fn the_speaker_table_covers_the_amp_block() {
        let all = cabinets();
        assert_eq!(all.len(), 13);
        assert_eq!(all[0].id, 0);
        assert_eq!(all[0].name, "Off (direct)");
        assert_eq!(all.last().map(|cabinet| cabinet.id), Some(12));
    }
}
