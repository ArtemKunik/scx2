//! NUX Mighty Plug Pro MIDI framing.
//!
//! The desktop editor talks to the device over USB-MIDI. The mobile app uses
//! BLE-MIDI, which adds `0x80 0x80` packet headers before a SysEx message and
//! `0x80` before the terminating `0xF7`. Those bytes are BLE transport framing,
//! not MIDI data: on USB the message is a normal `F0 ... F7` SysEx.
//!
//! Private frame shape:
//!   F0 43 58 70 <msg> <dir> <data...> F7
//! where 0x43 0x58 is Cherub Technology's SysEx id, 0x70 is the "private"
//! privacy byte, msg is one of `Msg`, and dir is one of `Dir`.
//!
//! Public firmware request is simply `F0 43 58 00 F7`.

pub const SYSEX_START: u8 = 0xF0;
pub const SYSEX_END: u8 = 0xF7;
pub const VENDOR_0: u8 = 0x43; // 'C'
pub const VENDOR_1: u8 = 0x58; // 'X'
pub const PRIVATE: u8 = 0x70;
pub const PUBLIC: u8 = 0x00;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Dir {
    Get = 0,
    Set = 1,
    Req = 2,
    Ack = 3,
    Cmd = 4,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Msg {
    CpuRun = 0x05,
    SwapPreset = 0x06,
    CopyPreset = 0x07,
    IrSaveAs = 0x08,
    CrcName = 0x09,
    Manual = 0x0A,
    Preset = 0x0B,
    CurPreset = 0x0C,
    ModuleLink = 0x0D,
    Global = 0x0E,
    MidiCc = 0x0F,
    CabData = 0x10,
    CabCurve = 0x11,
    PresetName = 0x12,
    PedalSet = 0x13,
    SystemSet = 0x14,
    CurState = 0x15,
    IrDelete = 0x16,
    Cutover = 0x17,
    Loop = 0x18,
    Drum = 0x19,
    CabName = 0x1A,
    BtSet = 0x1B,
    SpkSet = 0x1C,
    ParaInit = 0x60,
    Welcome = 0x61,
    QtVersion = 0x62,
    UacEffect = 0x63,
    UacTrans = 0x64,
    UacSave = 0x65,
    TunerSettings = 0x6F,
    VolDisplay = 0x74,
    SpecCmd = 0x75,
    HwVersion = 0x76,
    CodecSet = 0x77,
    TftSet = 0x78,
    SnapshotCmd = 0x79,
    Snapshot = 0x7A,
    Reset = 0x7B,
    IrInfo = 0x7C,
    DevInfo = 0x7D,
    SendCmd = 0x7E,
}

pub fn sysex_pro(msg: u8, dir: u8, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(8 + data.len());
    v.extend_from_slice(&[SYSEX_START, VENDOR_0, VENDOR_1, PRIVATE, msg, dir]);
    v.extend_from_slice(data);
    v.push(SYSEX_END);
    v
}

pub fn firmware_request() -> Vec<u8> {
    vec![SYSEX_START, VENDOR_0, VENDOR_1, PUBLIC, SYSEX_END]
}

/// A small set of strictly read-only requests. Nothing here uses Dir::Set.
pub fn probe_requests() -> Vec<(&'static str, Vec<u8>)> {
    vec![
        ("firmware", firmware_request()),
        ("preset 0", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[0])),
        ("preset 1", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[1])),
        ("preset 2", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[2])),
        ("preset 3", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[3])),
        ("preset 4", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[4])),
        ("preset 5", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[5])),
        ("preset 6", sysex_pro(Msg::Preset as u8, Dir::Req as u8, &[6])),
        ("current preset", sysex_pro(Msg::CurPreset as u8, Dir::Req as u8, &[])),
        ("system settings", sysex_pro(Msg::SystemSet as u8, Dir::Req as u8, &[])),
        ("current state", sysex_pro(Msg::CurState as u8, Dir::Req as u8, &[])),
        ("module links", sysex_pro(Msg::ModuleLink as u8, Dir::Get as u8, &[])),
        ("drum data", sysex_pro(Msg::Drum as u8, Dir::Req as u8, &[])),
        ("ir name 34", sysex_pro(Msg::CrcName as u8, Dir::Req as u8, &[34])),
        ("ir name 35", sysex_pro(Msg::CrcName as u8, Dir::Req as u8, &[35])),
        ("device info", sysex_pro(Msg::DevInfo as u8, Dir::Get as u8, &[])),
        ("hw version", sysex_pro(Msg::HwVersion as u8, Dir::Get as u8, &[])),
        // Not used by mightier_amp, but the constant exists. A read-only poke.
        ("cpu run", sysex_pro(Msg::CpuRun as u8, Dir::Get as u8, &[])),
    ]
}

/// Decode a MIDI message into a short human-readable line.
pub fn describe(m: &[u8]) -> String {
    if m.is_empty() {
        return "<empty>".into();
    }
    match m[0] {
        0x80..=0x8F => {
            if m.len() >= 2 {
                format!("note off ch{} note={} vel={}", (m[0] & 0x0F) + 1, m[1], m[2.min(m.len() - 1)])
            } else {
                hex(m)
            }
        }
        0x90..=0x9F => {
            if m.len() >= 3 {
                format!("note on  ch{} note={} vel={}", (m[0] & 0x0F) + 1, m[1], m[2])
            } else {
                hex(m)
            }
        }
        0xB0..=0xBF => {
            if m.len() >= 3 {
                format!("CC       ch{} cc={} value={}", (m[0] & 0x0F) + 1, m[1], m[2])
            } else {
                hex(m)
            }
        }
        0xC0..=0xCF => {
            if m.len() >= 2 {
                format!("PC       ch{} program={}", (m[0] & 0x0F) + 1, m[1])
            } else {
                hex(m)
            }
        }
        0xE0..=0xEF => {
            if m.len() >= 3 {
                let v = (m[1] as u16) | ((m[2] as u16) << 7);
                format!("pitch    ch{} value={}", (m[0] & 0x0F) + 1, v)
            } else {
                hex(m)
            }
        }
        SYSEX_START => describe_sysex(m),
        _ => hex(m),
    }
}

fn describe_sysex(m: &[u8]) -> String {
    if m.len() >= 4 && m[1] == VENDOR_0 && m[2] == VENDOR_1 {
        let privacy = m[3];
        if privacy == PUBLIC {
            let body = &m[4..m.len().saturating_sub(1)];
            let text: String = body
                .iter()
                .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { '.' })
                .collect();
            return format!("SysEx public  len={} body={} text=\"{}\"", m.len(), hex(body), text.trim_end_matches('.'));
        }
        if privacy == PRIVATE && m.len() >= 6 {
            let msg = m[4];
            let dir = m[5];
            let body = &m[6..m.len().saturating_sub(1)];
            return format!(
                "SysEx private msg=0x{:02X} dir={} len={} data={}",
                msg,
                dir,
                m.len(),
                hex(body)
            );
        }
        return format!("SysEx nux privacy=0x{:02X} len={} {}", privacy, m.len(), hex(m));
    }
    format!("SysEx len={} {}", m.len(), hex(m))
}

pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i != 0 {
            s.push(' ');
        }
        s.push_str(&format!("{:02X}", b));
    }
    s
}
