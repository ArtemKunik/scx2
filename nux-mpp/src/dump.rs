//! Read-only capture + decode of the Mighty Plug Pro's state.
//!
//! Preset payload layout (128 bytes, after the preset index byte) follows
//! `PresetDataIndexPlugPro` from the MIT-licensed mightier_amp project:
//!   0..9    effect-type/enable bytes (bit 0x40 = disabled)
//!   84      master/patch level
//!   89..97  effect chain order (9 slots)
//!   100..115 preset name (ASCII, NUL padded)
//! The exact meaning of every effect parameter still comes from the
//! per-effect tables; this dump keeps the raw bytes so nothing is lost.

use crate::midi;
use crate::protocol;
use anyhow::Result;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub fn capture(port: &str, seconds: u64) -> Result<Value> {
    let mut m = midi::connect(port)?;
    eprintln!("input : {}", m.input_name);
    eprintln!("output: {}", m.output_name);

    for (name, frame) in protocol::probe_requests() {
        eprintln!("request: {} ({})", name, protocol::hex(&frame));
        m.send(&frame)?;
        std::thread::sleep(Duration::from_millis(90));
    }

    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut messages: Vec<Vec<u8>> = Vec::new();
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(150)) {
            Ok(msg) => messages.push(msg),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        // Replies normally arrive well before the deadline; keep a small tail
        // window so the command does not sit idle for the full duration.
        if !messages.is_empty() && deadline.saturating_duration_since(Instant::now()) > Duration::from_secs(1) {
            if messages.len() >= 18 {
                break;
            }
        }
    }
    let _ = &mut m.input;

    Ok(parse(&messages))
}

fn parse(messages: &[Vec<u8>]) -> Value {
    let mut firmware: Option<Value> = None;
    let mut current_preset: Option<u64> = None;
    let mut presets: Vec<Value> = Vec::new();
    let mut system: Option<Value> = None;
    let mut current_state: Option<Value> = None;
    let mut module_order: Option<Value> = None;
    let mut drums: Option<Value> = None;
    let mut ir_names: Vec<Value> = Vec::new();
    let mut unsupported: Vec<Value> = Vec::new();
    let mut unrecognised: Vec<Value> = Vec::new();

    for m in messages {
        if m.len() < 4 || m[0] != protocol::SYSEX_START || m[1] != protocol::VENDOR_0 || m[2] != protocol::VENDOR_1 {
            unrecognised.push(json!({ "hex": protocol::hex(m) }));
            continue;
        }
        let privacy = m[3];
        let body = &m[4..m.len().saturating_sub(1)];

        if privacy == 0x10 {
            let date = body
                .get(0..8)
                .map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').to_string())
                .unwrap_or_default();
            let text = body
                .iter()
                .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { '.' })
                .collect::<String>();
            firmware = Some(json!({
                "date": date,
                "raw": protocol::hex(body),
                "ascii": text,
            }));
            continue;
        }

        if privacy != 0x70 || m.len() < 6 {
            unrecognised.push(json!({ "hex": protocol::hex(m) }));
            continue;
        }

        let msg = m[4];
        let dir = m[5];
        let data = &m[6..m.len().saturating_sub(1)];

        match msg {
            0x0B if dir == 2 && !data.is_empty() => {
                if let Some(p) = decode_preset(data) {
                    presets.push(p);
                }
            }
            0x0C if dir == 2 && !data.is_empty() => {
                current_preset = Some(data[0] as u64);
            }
            0x14 if dir == 2 => {
                system = Some(json!({
                    "mic_mute": data.get(1).copied().unwrap_or(0) > 0,
                    "rec_level": data.get(15).copied().unwrap_or(0),
                    "playback_level": data.get(16).copied().unwrap_or(0),
                    "routing_mode": data.get(17).copied().unwrap_or(0),
                    "usb_dry_wet": data.get(18).copied().unwrap_or(0),
                    "active_channels_bits": data.get(19).copied().unwrap_or(0),
                    "mic_volume": data.get(20).copied().unwrap_or(0),
                    "raw": protocol::hex(data),
                }));
            }
            0x15 if dir == 2 => {
                current_state = Some(json!({
                    "raw": protocol::hex(data),
                }));
            }
            0x0D if dir == 2 => {
                let count = data.first().copied().unwrap_or(0) as usize;
                let order: Vec<u8> = data.iter().skip(1).take(count).copied().collect();
                module_order = Some(json!({ "count": count, "order": order, "raw": protocol::hex(data) }));
            }
            0x19 if dir == 2 => {
                drums = Some(json!({
                    "enabled": data.first().copied().unwrap_or(0) != 0,
                    "style": data.get(1).copied().unwrap_or(0),
                    "volume": data.get(2).copied().unwrap_or(0),
                    "bass": data.get(3).copied().unwrap_or(0),
                    "middle": data.get(4).copied().unwrap_or(0),
                    "treble": data.get(5).copied().unwrap_or(0),
                    "tempo": ((data.get(6).copied().unwrap_or(0) as u16) << 7)
                        | data.get(7).copied().unwrap_or(0) as u16,
                    "raw": protocol::hex(data),
                }));
            }
            0x09 if dir == 2 => {
                ir_names.push(json!({
                    "index_byte": data.first().copied(),
                    "raw": protocol::hex(data),
                }));
            }
            0x7F => {
                unsupported.push(json!({ "msg": msg, "dir": dir, "raw": protocol::hex(data) }));
            }
            _ => {
                unrecognised.push(json!({
                    "msg": msg,
                    "dir": dir,
                    "raw": protocol::hex(data),
                }));
            }
        }
    }

    presets.sort_by_key(|p| p.get("index").and_then(Value::as_u64).unwrap_or(0));

    json!({
        "device": "NUX Mighty Plug Pro (NMP-03)",
        "firmware": firmware,
        "current_preset": current_preset,
        "presets": presets,
        "system": system,
        "current_state": current_state,
        "module_order": module_order,
        "drums": drums,
        "ir_names": ir_names,
        "unsupported": unsupported,
        "unrecognised": unrecognised,
    })
}

fn decode_preset(data: &[u8]) -> Option<Value> {
    // data[0] is the preset index; the 128-byte preset payload follows.
    let index = *data.first()? as u64;
    let payload = &data[1..];

    let name = if payload.len() >= 116 {
        let bytes = &payload[100..116];
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        String::from_utf8_lossy(&bytes[..end]).trim().to_string()
    } else {
        String::new()
    };

    let slots: Vec<Value> = (0..10)
        .filter_map(|i| {
            let b = *payload.get(i)?;
            Some(json!({
                "slot": i,
                "raw": b,
                "effect_index": b & 0x3F,
                "enabled": (b & 0x40) == 0,
            }))
        })
        .collect();

    let order: Vec<u8> = payload.iter().skip(89).take(9).copied().collect();
    let master = payload.get(84).copied();

    Some(json!({
        "index": index,
        "name": name,
        "master": master,
        "slots": slots,
        "order": order,
        "payload_len": payload.len(),
        "payload_hex": protocol::hex(payload),
    }))
}
