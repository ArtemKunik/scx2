//! Model and parameter metadata for the Mighty Plug Pro, generated from the
//! MIT-licensed `mightier_amp` sources by `tools/gen_effects.py`.
//!
//! Every effect block in a preset has a fixed payload offset and CC number.
//! What changes per model is the list of parameters: name, display formatter,
//! default value. That is what makes a real editor possible instead of raw
//! hex.

use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Catalog {
    pub source: String,
    pub kinds: Vec<Kind>,
}

#[derive(Deserialize)]
pub struct Kind {
    pub id: String,
    pub label: String,
    pub head_offset: usize,
    pub head_cc: u8,
    pub models: Vec<Model>,
}

#[derive(Deserialize)]
pub struct Model {
    pub index: u8,
    pub name: String,
    pub category: Option<String>,
    pub params: Vec<Param>,
}

#[derive(Deserialize)]
pub struct Param {
    pub name: String,
    pub default: u8,
    pub offset: usize,
    /// `None` when the source marks the controller as unknown (CC 0).
    pub cc: Option<u8>,
    pub formatter: Option<String>,
    pub master: bool,
}

pub fn catalog() -> &'static Catalog {
    static CATALOG: OnceLock<Catalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        serde_json::from_str(include_str!("../data/effects.json"))
            .expect("data/effects.json is generated and must parse")
    })
}

impl Kind {
    pub fn model(&self, index: u8) -> Option<&Model> {
        self.models.iter().find(|m| m.index == index)
    }
}

impl Param {
    pub fn label(&self, raw: u8) -> String {
        label(self.formatter.as_deref(), raw)
    }
}

/// A switch-style parameter: discrete positions rather than a 0..127 range.
pub struct Switch {
    pub title: &'static str,
    pub labels: &'static [&'static str],
    pub values: &'static [u8],
}

impl Switch {
    pub fn index_of(&self, raw: u8) -> Option<usize> {
        self.values
            .iter()
            .position(|&v| v == raw)
            .or_else(|| {
                // Fall back to the closest position so odd stored values still
                // render something sensible.
                self.values
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, &v)| (v as i16 - raw as i16).abs())
                    .map(|(i, _)| i)
            })
    }

    pub fn label(&self, raw: u8) -> String {
        self.index_of(raw)
            .map(|i| self.labels[i].to_string())
            .unwrap_or_else(|| raw.to_string())
    }
}

const TEMPO: [f64; 5] = [
    0.07972789115646259,
    0.16124716553287982,
    0.5031292517006802,
    0.7398412698412699,
    1.1972789115646258,
];
const TEMPO_PRO: [f64; 5] = [
    0.07972789115646259,
    0.16124716553287982,
    0.5031292517006802,
    0.7398412698412699,
    0.9902292,
];
const TEMPO_PRO_MOD: [f64; 5] = [0.01825, 0.198292, 0.5982083, 1.0399583, 1.1918125];
const TEMPO_PRO_ANALOG: [f64; 5] = [
    0.0402708333333333,
    0.1602916666666667,
    0.2803125,
    0.3307291666666667,
    0.4007708333333333,
];
const TEMPO_PRO_TAPE: [f64; 5] = [
    0.0533125,
    0.1883125,
    0.3980416666666667,
    0.4881458333333333,
    0.5459375,
];

pub fn switch(formatter: &str) -> Option<Switch> {
    let s = match formatter {
        "brightMode" | "boostMode" => Switch {
            title: "Bright:",
            labels: &["Off", "On"],
            values: &[0, 127],
        },
        "brightModePro" | "boostModePro" => Switch {
            title: "Bright:",
            labels: &["Off", "On"],
            values: &[0, 1],
        },
        "vibeMode" => Switch {
            title: "Mode:",
            labels: &["Vibe", "Chorus"],
            values: &[0, 127],
        },
        "vibeModePro" => Switch {
            title: "Mode:",
            labels: &["Chorus", "Vibrato"],
            values: &[0, 1],
        },
        "contourMode" => Switch {
            title: "Contour:",
            labels: &["Vintage", "Off", "Modern"],
            values: &[0, 64, 127],
        },
        "scfMode" => Switch {
            title: "Mode:",
            labels: &["Chorus", "P.M.", "Flanger"],
            values: &[0, 1, 2],
        },
        "touchWahFormatter" => Switch {
            title: "Type:",
            labels: &["Cry", "VX", "Full", "Talk"],
            values: &[0, 32, 64, 96],
        },
        "touchWahFormatterLiteMk2" => Switch {
            title: "Type:",
            labels: &["Cry", "VX", "Full", "Talk"],
            values: &[0, 1, 2, 3],
        },
        "touchWahDirectionFormatterPro" => Switch {
            title: "Up/Down:",
            labels: &["Down", "Up"],
            values: &[0, 1],
        },
        _ => return None,
    };
    Some(s)
}

/// Display string for a raw parameter value.
pub fn label(formatter: Option<&str>, raw: u8) -> String {
    let f = formatter.unwrap_or("percentageMPPro");
    if let Some(sw) = switch(f) {
        return sw.label(raw);
    }
    match f {
        "percentageMPPro" => format!("{raw}%"),
        "percentage" => format!("{:.0}%", raw as f64 / 127.0 * 100.0),
        "decibelMPPro" => format!("{:+.1} dB", raw as f64 / 100.0 * 24.0 - 12.0),
        "decibelEQ" => format!("{:+.1} dB", raw as f64 / 100.0 * 30.0 - 15.0),
        "lowFreqFormatter" => format!("{:.0} Hz", raw as f64 / 100.0 * 280.0 + 20.0),
        "highFreqFormatter" => {
            let lo = 5000f64.log10();
            let hi = 20000f64.log10();
            let a = lo + (hi - lo) * (raw as f64 / 100.0);
            format!("{:.0} Hz", 10f64.powf(a))
        }
        "tempo" => tempo_label(raw as f64 / 127.0 * 100.0, &TEMPO),
        "tempoPro" => tempo_label(raw as f64, &TEMPO_PRO),
        "tempoProMod" => tempo_label(raw as f64, &TEMPO_PRO_MOD),
        "tempoProAnalog" => tempo_label(raw as f64, &TEMPO_PRO_ANALOG),
        "tempoProTapeEcho" => tempo_label(raw as f64, &TEMPO_PRO_TAPE),
        _ => format!("{raw}"),
    }
}

fn tempo_label(percent: f64, table: &[f64; 5]) -> String {
    let p = percent.clamp(0.0, 100.0);
    let t = p / 25.0;
    let lo = t.floor() as usize;
    let hi = t.ceil() as usize;
    let frac = t - lo as f64;
    let time = table[lo.min(4)] * (1.0 - frac) + table[hi.min(4)] * frac;
    if time <= 0.0 {
        return "-".to_string();
    }
    format!("{:.1} BPM", 60.0 / time)
}
