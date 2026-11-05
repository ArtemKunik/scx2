//! Preset read/write/commit for the Mighty Plug Pro.
//!
//! The device keeps a volatile "live" preset. Edits are MIDI CCs into that
//! buffer; flash is only touched by the explicit save command:
//!
//!   F0 43 58 70 75 01 30 <slot> F7
//!
//! This module replays a captured 128-byte preset payload as CCs. Head bytes
//! already contain the effect index plus the 0x40 bypass bit, so they can be
//! sent verbatim. Parameter bytes are 7-bit and map to the CC ranges below
//! (PresetDataIndexPlugPro / MidiCCValuesPro, MIT: mightier_amp).

use crate::midi::Midi;
use crate::protocol::{self, Dir, Msg};
use anyhow::{bail, Context, Result};
use std::time::{Duration, Instant};

pub const PRESET_LEN: usize = 128;
pub const NAME_OFF: usize = 100;
pub const NAME_LEN: usize = 16;
pub const MASTER_OFF: usize = 84;
pub const ORDER_OFF: usize = 89;
pub const ORDER_LEN: usize = 9;

/// The order field at 89 can have a leading marker byte (or WAH id) before the
/// nine real chain entries. The reference app scans up to three bytes for the
/// first valid effect id; do the same.
pub fn order_slice(payload: &[u8]) -> &[u8] {
    let mut start = ORDER_OFF;
    for _ in 0..3 {
        if start + ORDER_LEN <= payload.len() && !(1..=9).contains(&payload[start]) {
            start += 1;
        } else {
            break;
        }
    }
    let end = (start + ORDER_LEN).min(payload.len());
    &payload[start..end]
}

/// One effect block. `head_off` is the preset-byte index of the type/enable
/// byte; `para_off`/`cc_base` are the first parameter byte and its CC number.
pub struct Block {
    pub name: &'static str,
    pub head_cc: u8,
    pub head_off: usize,
    pub para_off: usize,
    pub cc_base: u8,
    pub len: usize,
}

pub const BLOCKS: [Block; 9] = [
    Block { name: "cmp", head_cc: 1, head_off: 1, para_off: 15, cc_base: 13, len: 4 },
    Block { name: "efx", head_cc: 2, head_off: 2, para_off: 20, cc_base: 17, len: 6 },
    Block { name: "amp", head_cc: 3, head_off: 3, para_off: 27, cc_base: 23, len: 8 },
    Block { name: "eq",  head_cc: 4, head_off: 4, para_off: 36, cc_base: 31, len: 12 },
    Block { name: "ng",  head_cc: 5, head_off: 5, para_off: 49, cc_base: 43, len: 4 },
    Block { name: "mod", head_cc: 6, head_off: 6, para_off: 54, cc_base: 47, len: 6 },
    Block { name: "dly", head_cc: 7, head_off: 7, para_off: 61, cc_base: 53, len: 8 },
    Block { name: "rvb", head_cc: 8, head_off: 8, para_off: 70, cc_base: 61, len: 4 },
    Block { name: "cab", head_cc: 9, head_off: 9, para_off: 75, cc_base: 65, len: 6 },
];

pub fn read_preset(m: &mut Midi, slot: u8) -> Result<Vec<u8>> {
    m.drain();
    m.send(&protocol::sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[slot]))?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(msg) => {
                if let Some((privacy, ty, dir, data)) = parse_private(&msg) {
                    if privacy == 0x70 && ty == Msg::Preset as u8 && dir == 2 {
                        if data.first().copied() == Some(slot) && data.len() >= 1 + PRESET_LEN {
                            return Ok(data[1..1 + PRESET_LEN].to_vec());
                        }
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    bail!("no preset reply for slot {} (device asleep or port busy?)", slot)
}

pub fn read_current(m: &mut Midi) -> Result<Vec<u8>> {
    m.drain();
    m.send(&protocol::sysex_pro(Msg::CurPreset as u8, Dir::Req as u8, &[]))?;
    let deadline = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(100)) {
            Ok(msg) => {
                if let Some((privacy, ty, dir, data)) = parse_private(&msg) {
                    if privacy == 0x70 && ty == Msg::CurPreset as u8 && dir == 2 && data.len() >= 1 + PRESET_LEN {
                        return Ok(data[1..1 + PRESET_LEN].to_vec());
                    }
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    bail!("no current-preset reply")
}

fn parse_private(msg: &[u8]) -> Option<(u8, u8, u8, &[u8])> {
    if msg.len() < 8 || msg[0] != protocol::SYSEX_START || msg[1] != protocol::VENDOR_0 || msg[2] != protocol::VENDOR_1 {
        return None;
    }
    let privacy = msg[3];
    if privacy != 0x70 {
        return Some((privacy, 0, 0, &[]));
    }
    Some((privacy, msg[4], msg[5], &msg[6..msg.len() - 1]))
}

pub fn frames_for_payload(payload: &[u8]) -> Result<Vec<Vec<u8>>> {
    if payload.len() < PRESET_LEN {
        bail!("preset payload is {} bytes, expected at least {}", payload.len(), PRESET_LEN);
    }
    let mut frames = Vec::new();

    // Heads first, so each block has selected its model before parameters.
    for b in &BLOCKS {
        frames.push(cc(b.head_cc, payload[b.head_off]));
    }
    // Then every parameter, verbatim.
    for b in &BLOCKS {
        for i in 0..b.len {
            frames.push(cc(b.cc_base + i as u8, payload[b.para_off + i]));
        }
    }
    // Patch level and chain order.
    frames.push(cc(73, payload[MASTER_OFF]));
    let order = order_slice(payload);
    let mut data = vec![order.len() as u8];
    data.extend_from_slice(order);
    frames.push(protocol::sysex_pro(Msg::ModuleLink as u8, Dir::Set as u8, &data));

    Ok(frames)
}

pub fn apply(m: &mut Midi, payload: &[u8]) -> Result<usize> {
    let frames = frames_for_payload(payload)?;
    for f in &frames {
        m.send(f)?;
        // A tiny gap keeps the WinRT MIDI queue from bunching all 60+ CCs into
        // one burst on this device. It is still effectively instant.
        std::thread::sleep(Duration::from_millis(4));
    }
    Ok(frames.len())
}

pub fn commit(m: &mut Midi, slot: u8) -> Result<()> {
    if slot > 6 {
        bail!("slot {} out of range (0-6)", slot);
    }
    m.send(&protocol::sysex_pro(Msg::SpecCmd as u8, Dir::Set as u8, &[0x30, slot]))?;
    Ok(())
}

/// Full-payload write, verified on hardware: `F0 43 58 70 0B 01 <slot> <128> F7`.
/// This writes the preset (including its 16-byte name) in one frame.
pub fn write_full(m: &mut Midi, slot: u8, payload: &[u8]) -> Result<()> {
    if slot > 6 {
        bail!("slot {} out of range (0-6)", slot);
    }
    if payload.len() < PRESET_LEN {
        bail!("payload is {} bytes, expected at least {}", payload.len(), PRESET_LEN);
    }
    let mut data = vec![slot];
    data.extend_from_slice(&payload[..PRESET_LEN]);
    m.drain();
    m.send(&protocol::sysex_pro(Msg::Preset as u8, Dir::Set as u8, &data))?;
    std::thread::sleep(Duration::from_millis(350));
    Ok(())
}

pub fn set_name(payload: &mut [u8], name: &str) {
    if payload.len() < NAME_OFF + NAME_LEN {
        return;
    }
    let mut bytes = name.as_bytes().to_vec();
    bytes.truncate(NAME_LEN);
    bytes.resize(NAME_LEN, 0);
    payload[NAME_OFF..NAME_OFF + NAME_LEN].copy_from_slice(&bytes);
}

pub fn rename(m: &mut Midi, slot: u8, name: &str) -> Result<()> {
    let mut payload = read_preset(m, slot)?;
    set_name(&mut payload, name);
    write_full(m, slot, &payload)
}

pub fn name_of(payload: &[u8]) -> String {
    if payload.len() < NAME_OFF + NAME_LEN {
        return String::new();
    }
    let bytes = &payload[NAME_OFF..NAME_OFF + NAME_LEN];
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim_end().to_string()
}

pub fn summary(payload: &[u8]) -> String {
    let mut s = String::new();
    s.push_str(&format!("name       {:?}\n", name_of(payload)));
    s.push_str(&format!("master     {}\n", payload.get(MASTER_OFF).copied().unwrap_or(0)));
    s.push_str("blocks\n");
    for b in &BLOCKS {
        let head = payload.get(b.head_off).copied().unwrap_or(0);
        s.push_str(&format!(
            "  {:<3} head={:#04X} index={:<2} {:<3} params={}\n",
            b.name,
            head,
            head & 0x3F,
            if head & 0x40 == 0 { "ON" } else { "BYP" },
            protocol::hex(&payload[b.para_off..b.para_off + b.len])
        ));
    }
    s.push_str(&format!(
        "order      {}\n",
        protocol::hex(order_slice(payload))
    ));
    s
}

pub fn cc(controller: u8, value: u8) -> Vec<u8> {
    vec![0xB0, controller & 0x7F, value & 0x7F]
}

pub fn describe_frame(f: &[u8]) -> String {
    if f.len() == 3 && f[0] == 0xB0 {
        format!("CC {} = {}", f[1], f[2])
    } else {
        protocol::hex(f)
    }
}

pub fn read_ir_names(m: &mut Midi, start: u8, count: u8) -> Result<Vec<(u8, Vec<u8>)>> {
    let mut out = Vec::new();
    for i in 0..count {
        let index = start + i;
        m.drain();
        m.send(&protocol::sysex_pro(Msg::CrcName as u8, Dir::Req as u8, &[index]))?;
        let deadline = Instant::now() + Duration::from_millis(600);
        let mut got = None;
        while Instant::now() < deadline {
            match m.rx.recv_timeout(Duration::from_millis(80)) {
                Ok(msg) => {
                    if let Some((privacy, ty, dir, data)) = parse_private(&msg) {
                        if privacy == 0x70 && ty == Msg::CrcName as u8 && dir == 2 && !data.is_empty() {
                            got = Some(data.to_vec());
                            break;
                        }
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(d) = got {
            out.push((index, d));
        } else {
            out.push((index, Vec::new()));
        }
    }
    Ok(out)
}

/// Decode an IR-name reply.
///
/// The payload is a 7-byte header (`index, 00, 02, 00, 00, 00, 00`) followed by
/// the name packed 3 bytes per 2 characters. Trying offset 7 first matters:
/// starting one byte later still yields printable text, but the wrong text.
pub fn decode_ir_name(data: &[u8]) -> Option<String> {
    for start in [7usize, 8, 9] {
        if data.len() <= start + 3 {
            continue;
        }
        let mut out = Vec::new();
        let mut i = start;
        while i + 2 < data.len() {
            let a = data[i];
            let b = data[i + 1];
            let c = data[i + 2];
            if a == 0 && b == 0 && c == 0 {
                break;
            }
            out.push(((a & 0x01) << 6) | (b >> 1));
            out.push(c);
            i += 3;
        }
        // Stop at the first NUL and require a fully printable result; the old
        // check accepted stray control bytes and returned garbage names.
        let text: Vec<u8> = out.iter().copied().take_while(|&b| b != 0).collect();
        if text.len() >= 2 && text.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
            let s = String::from_utf8_lossy(&text).trim_end().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

pub fn parse_hex(text: &str) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for tok in text.split_whitespace() {
        let b = u8::from_str_radix(tok.trim_start_matches("0x"), 16)
            .with_context(|| format!("bad hex byte {:?}", tok))?;
        out.push(b);
    }
    Ok(out)
}

/// One decoded effect block, for display in the GUI.
#[derive(Clone, Debug)]
pub struct BlockRow {
    pub name: &'static str,
    pub index: u8,
    pub enabled: bool,
    pub params: Vec<u8>,
}

pub fn blocks(payload: &[u8]) -> Vec<BlockRow> {
    BLOCKS
        .iter()
        .map(|b| {
            let head = payload.get(b.head_off).copied().unwrap_or(0);
            let end = (b.para_off + b.len).min(payload.len());
            let params = if b.para_off < payload.len() {
                payload[b.para_off..end].to_vec()
            } else {
                Vec::new()
            };
            BlockRow {
                name: b.name,
                index: head & 0x3F,
                enabled: head & 0x40 == 0,
                params,
            }
        })
        .collect()
}

/// Load a payload from an `export` file (single preset) or a `backup` file
/// (all seven). Shared by the CLI and the GUI.
pub fn load_restore(value: &serde_json::Value, slot: Option<u8>) -> Result<(Vec<u8>, u8)> {
    if let Some(hex) = value.get("payload_hex").and_then(|v| v.as_str()) {
        let target = slot
            .or_else(|| value.get("slot").and_then(|v| v.as_u64()).map(|v| v as u8))
            .context("file has no slot; pass --slot")?;
        return Ok((parse_hex(hex)?, target));
    }
    let target = slot.context("backup contains all slots; pass --slot")?;
    let presets = value
        .get("presets")
        .and_then(|v| v.as_array())
        .context("file has neither payload_hex nor presets[]")?;
    for p in presets {
        let s = p.get("slot").and_then(|v| v.as_u64()).unwrap_or(u64::MAX) as u8;
        if s == target {
            let hex = p
                .get("payload_hex")
                .and_then(|v| v.as_str())
                .context("preset has no payload_hex")?;
            return Ok((parse_hex(hex)?, target));
        }
    }
    anyhow::bail!("backup has no slot {}", target)
}
