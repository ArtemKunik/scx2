//! WAV → NUX user-IR conversion and chunked upload.
//!
//! Decoded from the official Mighty Editor's `CABDATA` (0x10) path:
//!
//!   F0 43 58 70 10 01 <198 bytes> F7
//!
//! The 198 bytes are 66 16-bit words packed into 7-bit groups (3 bytes per
//! word). The first word is the slot (u32 LE, so the second word is zero);
//! the remaining 64 words are 32 little-endian float samples. 64 chunks make
//! a 2048-sample IR. The device ACKs each chunk with `10 03`.
//!
//! This path is one-way: the device does not expose a CABDATA GET, so an
//! upload is destructive and there is no read-back backup.

use crate::midi::Midi;
use crate::protocol;
use anyhow::{bail, Context, Result};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::path::Path;
use std::time::{Duration, Instant};

pub const IR_SAMPLES: usize = 2048;
pub const IR_RATE: u32 = 48_000;
pub const CHUNK_SAMPLES: usize = 32;
pub const USER_IR_FIRST: u8 = 34;
pub const USER_IR_LAST: u8 = 53;

pub fn info(path: impl AsRef<Path>) -> Result<String> {
    let reader = WavReader::open(path.as_ref()).with_context(|| format!("open {}", path.as_ref().display()))?;
    let spec = reader.spec();
    let frames = reader.len() as u64 / spec.channels.max(1) as u64;
    Ok(format!(
        "{} Hz, {} ch, {} bit {}, {} frames ({:.3} s)",
        spec.sample_rate,
        spec.channels,
        spec.bits_per_sample,
        match spec.sample_format {
            SampleFormat::Float => "float",
            SampleFormat::Int => "int",
        },
        frames,
        frames as f64 / spec.sample_rate as f64
    ))
}

/// Read a WAV as mono f32 at 48 kHz, then trim/pad to exactly `samples`.
pub fn load_mono_48k(input: impl AsRef<Path>, samples: usize) -> Result<Vec<f32>> {
    let input = input.as_ref();
    let mut reader = WavReader::open(input).with_context(|| format!("open {}", input.display()))?;
    let spec = reader.spec();
    if spec.channels == 0 {
        bail!("WAV has zero channels");
    }

    let mut mono: Vec<f32> = match spec.sample_format {
        SampleFormat::Float => {
            let all: Vec<f32> = reader
                .samples::<f32>()
                .collect::<std::result::Result<_, _>>()
                .context("read float samples")?;
            downmix(&all, spec.channels as usize)
        }
        SampleFormat::Int => {
            let max = (1i64 << (spec.bits_per_sample.saturating_sub(1))) as f32;
            let all: Vec<f32> = reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / max))
                .collect::<std::result::Result<_, _>>()
                .context("read int samples")?;
            downmix(&all, spec.channels as usize)
        }
    };

    if spec.sample_rate != IR_RATE {
        mono = resample_linear(&mono, spec.sample_rate, IR_RATE);
    }
    mono.resize(samples, 0.0);
    mono.truncate(samples);
    Ok(mono)
}

pub fn convert(input: impl AsRef<Path>, output: impl AsRef<Path>, reverse: bool, samples: usize) -> Result<()> {
    let input = input.as_ref();
    let output = output.as_ref();
    let mut mono = load_mono_48k(input, samples)?;
    if reverse {
        mono.reverse();
    }

    let out_spec = WavSpec {
        channels: 1,
        sample_rate: IR_RATE,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(output, out_spec).with_context(|| format!("create {}", output.display()))?;
    for s in &mono {
        writer.write_sample(*s)?;
    }
    writer.finalize()?;

    let raw = output.with_extension("f32");
    let mut bytes = Vec::with_capacity(mono.len() * 4);
    for s in &mono {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(&raw, bytes).with_context(|| format!("write {}", raw.display()))?;
    Ok(())
}

/// One CABDATA frame: slot header + 32 floats, 7-bit encoded.
pub fn encode_chunk(slot: u8, samples: &[f32]) -> Vec<u8> {
    let mut raw = [0u8; 132];
    raw[0] = slot;
    raw[1] = 0;
    raw[2] = 0;
    raw[3] = 0;
    for i in 0..CHUNK_SAMPLES {
        let s = samples.get(i).copied().unwrap_or(0.0);
        raw[4 + i * 4..8 + i * 4].copy_from_slice(&s.to_le_bytes());
    }

    let mut encoded = Vec::with_capacity(198);
    for i in 0..66 {
        let w = u16::from_le_bytes([raw[i * 2], raw[i * 2 + 1]]);
        encoded.push(((w >> 14) & 0x7F) as u8);
        encoded.push(((w >> 7) & 0x7F) as u8);
        encoded.push((w & 0x7F) as u8);
    }

    let mut frame = Vec::with_capacity(6 + encoded.len() + 1);
    frame.extend_from_slice(&[0xF0, 0x43, 0x58, 0x70, 0x10, 0x01]);
    frame.extend_from_slice(&encoded);
    frame.push(0xF7);
    frame
}

pub fn upload(m: &mut Midi, slot: u8, samples: &[f32], quiet: bool) -> Result<usize> {
    if !(USER_IR_FIRST..=USER_IR_LAST).contains(&slot) {
        bail!(
            "slot {} is outside the user-IR range {}..={} (1-based {}..{})",
            slot,
            USER_IR_FIRST,
            USER_IR_LAST,
            USER_IR_FIRST + 1,
            USER_IR_LAST + 1
        );
    }
    if samples.len() < IR_SAMPLES {
        bail!("need {} samples, got {}", IR_SAMPLES, samples.len());
    }
    let total = IR_SAMPLES / CHUNK_SAMPLES;
    for chunk in 0..total {
        let start = chunk * CHUNK_SAMPLES;
        let frame = encode_chunk(slot, &samples[start..start + CHUNK_SAMPLES]);
        m.send(&frame)?;
        wait_ack(m)?;
        if !quiet && (chunk % 8 == 0 || chunk + 1 == total) {
            eprintln!("  chunk {}/{}", chunk + 1, total);
        }
    }
    Ok(total)
}

fn wait_ack(m: &mut Midi) -> Result<()> {
    let deadline = Instant::now() + Duration::from_millis(1200);
    while Instant::now() < deadline {
        match m.rx.recv_timeout(Duration::from_millis(120)) {
            Ok(msg) => {
                if msg.len() >= 6
                    && msg[0] == protocol::SYSEX_START
                    && msg[1] == protocol::VENDOR_0
                    && msg[2] == protocol::VENDOR_1
                    && msg[3] == 0x70
                    && msg[4] == 0x10
                    && msg[5] == 0x03
                {
                    return Ok(());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    bail!("no CABDATA ACK (10 03); upload aborted")
}

fn downmix(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|frame| frame.iter().copied().sum::<f32>() / channels as f32)
        .collect()
}

fn resample_linear(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 {
        return Vec::new();
    }
    let out_len = ((input.len() as f64) * (to as f64) / (from as f64)).round() as usize;
    let mut out = Vec::with_capacity(out_len);
    let step = from as f64 / to as f64;
    for i in 0..out_len {
        let pos = i as f64 * step;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}
