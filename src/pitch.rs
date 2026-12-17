//! Pitch detection shared by the desktop editor and the phone app.
//!
//! The desktop tuner streams [`PitchTracker`] from its audio callback; Android
//! feeds the same tracker from `AudioTuner.kt`. Moving it here keeps the big
//! note and the six-string row identical on both screens.

use std::collections::VecDeque;

/// Guitar range, with a little room for drop tunings.
pub const MIN_FREQ: f32 = 55.0;
pub const MAX_FREQ: f32 = 1200.0;
/// About 120 ms of audio. Low E gets several cycles, which YIN needs.
pub const WINDOW_SECONDS: f32 = 0.12;
/// Below this RMS the input is treated as silence, not a note.
pub const SILENCE: f32 = 0.0008;
const YIN_THRESHOLD: f32 = 0.15;

const NOTE_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Standard tuning, low string first: (name, frequency at A4 = 440 Hz).
pub const STRINGS: [(&str, f32); 6] = [
    ("E2", 82.4069),
    ("A2", 110.0),
    ("D3", 146.8324),
    ("G3", 195.9977),
    ("B3", 246.9417),
    ("E4", 329.6276),
];

/// Standard tuning's open strings as MIDI note numbers, low string first.
const STANDARD_MIDI: [i32; 6] = [40, 45, 50, 55, 59, 64];

/// A guitar tuning: six open strings as semitone offsets from standard, low
/// string first. The six-string row probes these pitches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    pub name: &'static str,
    pub offsets: [i8; 6],
}

/// The tunings offered in the tuner. Standard comes first and is the default.
pub const TUNINGS: [Tuning; 11] = [
    Tuning {
        name: "Standard",
        offsets: [0, 0, 0, 0, 0, 0],
    },
    Tuning {
        name: "Drop D",
        offsets: [-2, 0, 0, 0, 0, 0],
    },
    Tuning {
        name: "Half Step Down",
        offsets: [-1, -1, -1, -1, -1, -1],
    },
    Tuning {
        name: "Full Step Down",
        offsets: [-2, -2, -2, -2, -2, -2],
    },
    Tuning {
        name: "Drop C#",
        offsets: [-3, 0, 0, 0, 0, 0],
    },
    Tuning {
        name: "Drop C",
        offsets: [-4, -2, -2, -2, -2, -2],
    },
    Tuning {
        name: "Drop B",
        offsets: [-5, -3, -3, -3, -3, -3],
    },
    Tuning {
        name: "DADGAD",
        offsets: [-2, 0, 0, 0, -2, -2],
    },
    Tuning {
        name: "Open G",
        offsets: [-2, -2, 0, 0, 0, -2],
    },
    Tuning {
        name: "Open D",
        offsets: [-2, 0, 0, -1, -2, -2],
    },
    Tuning {
        name: "Open E",
        offsets: [0, 2, 2, 1, 0, 0],
    },
];

impl Tuning {
    pub const STANDARD: Tuning = TUNINGS[0];

    /// MIDI note numbers of the six open strings, low string first.
    pub fn midi(&self) -> [i32; 6] {
        let mut notes = STANDARD_MIDI;
        for (note, offset) in notes.iter_mut().zip(self.offsets) {
            *note += offset as i32;
        }
        notes
    }

    /// Open-string frequencies in Hz, low string first.
    pub fn frequencies(&self) -> [f32; 6] {
        self.midi().map(midi_frequency)
    }

    /// Open-string names, e.g. `["E2", "A2", "D3", "G3", "B3", "E4"]`.
    pub fn string_names(&self) -> [String; 6] {
        self.midi().map(|midi| {
            let index = midi.rem_euclid(12) as usize;
            let octave = (midi / 12) - 1;
            format!("{}{octave}", NOTE_NAMES[index])
        })
    }
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning::STANDARD
    }
}

fn midi_frequency(midi: i32) -> f32 {
    440.0 * 2.0f32.powf((midi - 69) as f32 / 12.0)
}

/// A frequency rounded to the nearest equal-tempered note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    pub name: &'static str,
    pub octave: i32,
    /// Negative means flat, positive means sharp.
    pub cents: f32,
}

/// One pitch estimate and the signal level that produced it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub frequency: Option<f32>,
    pub level: f32,
}

impl Default for Reading {
    fn default() -> Self {
        Reading {
            frequency: None,
            level: 0.0,
        }
    }
}

/// How one open string is doing, whether or not the others are ringing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StringReading {
    /// False when the string is not part of what is sounding.
    pub active: bool,
    /// Negative is flat, positive sharp. Only meaningful when `active`.
    pub cents: f32,
    /// Strength of the string's fundamental and second harmonic.
    pub level: f32,
}

/// Everything one analysis window produced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Analysis {
    /// The monophonic estimate, used for the large note readout.
    pub reading: Reading,
    /// Per string estimates, used for the polyphonic row.
    pub strings: [StringReading; 6],
}

impl Default for Analysis {
    fn default() -> Self {
        Analysis {
            reading: Reading::default(),
            strings: [StringReading::default(); 6],
        }
    }
}

/// One stateless estimate for callers that only have a window, not a stream.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub frequency: Option<f32>,
    pub level: f32,
    pub note: Option<Note>,
}

impl Default for Estimate {
    fn default() -> Self {
        Estimate {
            frequency: None,
            level: 0.0,
            note: None,
        }
    }
}

/// Samples in one analysis window at this rate.
pub fn window_len(sample_rate: f32) -> usize {
    ((sample_rate * WINDOW_SECONDS) as usize).clamp(2048, 16_384)
}

/// Nearest note at A4 = 440 Hz.
pub fn note_for(frequency: f32) -> Option<Note> {
    if !frequency.is_finite() || frequency <= 0.0 {
        return None;
    }
    let midi = 69.0 + 12.0 * (frequency / 440.0).log2();
    let nearest = midi.round();
    let cents = (midi - nearest) * 100.0;
    let index = nearest.rem_euclid(12.0) as usize;
    let octave = (nearest / 12.0).floor() as i32 - 1;
    Some(Note {
        name: NOTE_NAMES[index],
        octave,
        cents: cents.clamp(-50.0, 50.0),
    })
}

/// Analyse the newest window of `samples`. Shorter input is reported as silence.
pub fn estimate(samples: &[f32], sample_rate: f32) -> Estimate {
    if !sample_rate.is_finite() || sample_rate <= 0.0 {
        return Estimate::default();
    }
    let window = window_len(sample_rate);
    if samples.len() < window {
        return Estimate::default();
    }
    let mut tracker = PitchTracker::new(sample_rate);
    let mut last = None;
    for sample in &samples[samples.len() - window..] {
        if let Some(analysis) = tracker.push(*sample) {
            last = Some(analysis);
        }
    }
    let Some(analysis) = last else {
        return Estimate::default();
    };
    Estimate {
        frequency: analysis.reading.frequency,
        level: analysis.reading.level,
        note: analysis.reading.frequency.and_then(note_for),
    }
}

/// Streaming YIN pitch detector with fixed buffers, safe to run in a callback.
pub struct PitchTracker {
    sample_rate: f32,
    window: usize,
    hop: usize,
    samples: VecDeque<f32>,
    work: Vec<f32>,
    difference: Vec<f32>,
    cumulative: Vec<f32>,
    min_lag: usize,
    max_lag: usize,
    /// Hann window, so the string probes do not leak between harmonics.
    hann: Vec<f32>,
    tuning: Tuning,
    probes: [StringProbe; 6],
}

/// One open string tracked by a narrow-band DFT. Comparing the phase of two
/// consecutive windows gives the frequency offset well below one FFT bin.
struct StringProbe {
    frequency: f32,
    /// Phase of the previous window, or `None` while the string is quiet.
    phase: Option<f32>,
    /// Smoothed last estimate, so the display does not flicker.
    cents: f32,
}

impl PitchTracker {
    pub fn new(sample_rate: f32) -> Self {
        Self::with_tuning(sample_rate, Tuning::STANDARD)
    }

    /// A tracker whose string probes follow `tuning` instead of standard.
    pub fn with_tuning(sample_rate: f32, tuning: Tuning) -> Self {
        let window = window_len(sample_rate);
        let hop = (window / 2).max(1);
        let min_lag = ((sample_rate / MAX_FREQ).floor() as usize).max(1);
        let max_lag = ((sample_rate / MIN_FREQ).ceil() as usize).clamp(min_lag + 1, window / 2);
        let hann = (0..window)
            .map(|index| {
                let phase = std::f32::consts::TAU * index as f32 / (window.max(2) - 1) as f32;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        PitchTracker {
            sample_rate,
            window,
            hop,
            samples: VecDeque::with_capacity(window),
            work: Vec::with_capacity(window),
            difference: vec![0.0; max_lag + 2],
            cumulative: vec![0.0; max_lag + 2],
            min_lag,
            max_lag,
            hann,
            tuning,
            probes: tuning.frequencies().map(|frequency| StringProbe {
                frequency,
                phase: None,
                cents: 0.0,
            }),
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn tuning(&self) -> Tuning {
        self.tuning
    }

    /// Retune the open-string probes. String phase history is dropped, so the
    /// next window starts clean.
    pub fn set_tuning(&mut self, tuning: Tuning) {
        if self.tuning == tuning {
            return;
        }
        self.tuning = tuning;
        let frequencies = tuning.frequencies();
        for (probe, frequency) in self.probes.iter_mut().zip(frequencies) {
            probe.frequency = frequency;
            probe.phase = None;
            probe.cents = 0.0;
        }
    }

    /// Feed one mono sample. Returns an analysis when a full window is ready.
    pub fn push(&mut self, sample: f32) -> Option<Analysis> {
        if !sample.is_finite() {
            return None;
        }
        if self.samples.len() == self.window {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
        if self.samples.len() < self.window {
            return None;
        }

        let analysis = self.analyze();
        for _ in 0..self.hop {
            self.samples.pop_front();
        }
        Some(analysis)
    }

    fn analyze(&mut self) -> Analysis {
        self.work.clear();
        self.work.extend(self.samples.iter().copied());

        // Remove DC before both RMS and pitch analysis. The amp's USB output
        // can carry a small offset, which biases the difference function.
        let mean = self.work.iter().sum::<f32>() / self.work.len() as f32;
        for sample in &mut self.work {
            *sample -= mean;
        }
        let level = (self.work.iter().map(|sample| sample * sample).sum::<f32>()
            / self.work.len() as f32)
            .sqrt();
        let frequency = if level >= SILENCE { self.yin() } else { None };
        let strings = analyse_strings(
            &self.work,
            &self.hann,
            &mut self.probes,
            self.sample_rate,
            self.hop,
            level,
        );
        Analysis {
            reading: Reading { frequency, level },
            strings,
        }
    }

    fn yin(&mut self) -> Option<f32> {
        let compare = self.work.len().saturating_sub(self.max_lag);
        if compare < self.min_lag * 2 {
            return None;
        }

        for tau in 1..=self.max_lag {
            let mut sum = 0.0;
            for index in 0..compare {
                let delta = self.work[index] - self.work[index + tau];
                sum += delta * delta;
            }
            self.difference[tau] = sum;
        }

        let mut running = 0.0;
        self.cumulative[0] = 1.0;
        for tau in 1..=self.max_lag {
            running += self.difference[tau];
            self.cumulative[tau] = if running > 0.0 {
                self.difference[tau] * tau as f32 / running
            } else {
                1.0
            };
        }

        let mut tau = self.min_lag;
        while tau <= self.max_lag {
            if self.cumulative[tau] < YIN_THRESHOLD {
                while tau + 1 <= self.max_lag && self.cumulative[tau + 1] < self.cumulative[tau] {
                    tau += 1;
                }
                let period = tau as f32 + parabolic_offset(&self.cumulative, tau);
                if period > 0.0 {
                    return Some(self.sample_rate / period);
                }
                return None;
            }
            tau += 1;
        }
        None
    }
}

/// Analyse all six open strings at once.
///
/// Each string gets a narrow-band DFT at its open frequency. Its magnitude says
/// whether the string is sounding; the phase advance between two windows says
/// how far it is from pitch, at a resolution far finer than one DFT bin.
fn analyse_strings(
    work: &[f32],
    hann: &[f32],
    probes: &mut [StringProbe; 6],
    sample_rate: f32,
    hop: usize,
    level: f32,
) -> [StringReading; 6] {
    let mut readings = [StringReading::default(); 6];
    let normalize = 2.0 / hann.iter().sum::<f32>().max(1e-6);
    let floor = (level * 0.15).max(0.0025);
    let hop = hop.max(1) as f32;

    for (index, probe) in probes.iter_mut().enumerate() {
        let (re, im) = dft(work, hann, probe.frequency, sample_rate);
        let fundamental = (re * re + im * im).sqrt() * normalize;
        let (re2, im2) = dft(work, hann, probe.frequency * 2.0, sample_rate);
        let harmonic = (re2 * re2 + im2 * im2).sqrt() * normalize;
        let strength = fundamental + 0.5 * harmonic;

        if strength < floor {
            probe.phase = None;
            continue;
        }

        let phase = im.atan2(re);
        let Some(previous) = probe.phase else {
            // First window of a note: no phase to compare against yet.
            probe.phase = Some(phase);
            probe.cents = 0.0;
            readings[index] = StringReading {
                active: true,
                cents: 0.0,
                level: strength,
            };
            continue;
        };
        probe.phase = Some(phase);

        let advance = wrap_phase(
            phase - previous - std::f32::consts::TAU * probe.frequency * hop / sample_rate,
        );
        let offset = advance * sample_rate / (std::f32::consts::TAU * hop);
        let raw = 1200.0 * (offset / probe.frequency + 1.0).log2();
        if raw.abs() > 90.0 {
            // Nearly a semitone out: some other note is ringing here.
            continue;
        }
        probe.cents = probe.cents * 0.45 + raw * 0.55;
        readings[index] = StringReading {
            active: true,
            cents: probe.cents.clamp(-50.0, 50.0),
            level: strength,
        };
    }
    readings
}

/// Real and imaginary parts of the DFT at `frequency`, Hann-windowed.
fn dft(work: &[f32], hann: &[f32], frequency: f32, sample_rate: f32) -> (f32, f32) {
    let step = -std::f64::consts::TAU * frequency as f64 / sample_rate as f64;
    let (step_re, step_im) = (step.cos(), step.sin());
    let (mut re, mut im) = (1.0f64, 0.0f64);
    let (mut sum_re, mut sum_im) = (0.0f64, 0.0f64);
    for (sample, window) in work.iter().zip(hann) {
        let value = *sample as f64 * *window as f64;
        sum_re += value * re;
        sum_im += value * im;
        let next_re = re * step_re - im * step_im;
        im = re * step_im + im * step_re;
        re = next_re;
    }
    (sum_re as f32, sum_im as f32)
}

fn wrap_phase(phase: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut wrapped = phase % tau;
    if wrapped > std::f32::consts::PI {
        wrapped -= tau;
    } else if wrapped < -std::f32::consts::PI {
        wrapped += tau;
    }
    wrapped
}

fn parabolic_offset(values: &[f32], tau: usize) -> f32 {
    let previous = values[tau - 1];
    let current = values[tau];
    let next = values[tau + 1];
    let denominator = previous - 2.0 * current + next;
    if denominator.abs() < f32::EPSILON {
        0.0
    } else {
        0.5 * (previous - next) / denominator
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frequency: f32, sample_rate: f32, seconds: f32) -> Vec<f32> {
        let count = (sample_rate * seconds) as usize;
        (0..count)
            .map(|index| {
                (std::f32::consts::TAU * frequency * index as f32 / sample_rate).sin() * 0.4
            })
            .collect()
    }

    #[test]
    fn names_the_nearest_note_and_its_offset() {
        let note = note_for(440.0).expect("A4");
        assert_eq!(note.name, "A");
        assert_eq!(note.octave, 4);
        assert!(note.cents.abs() < 0.01);

        let flat = note_for(440.0 * 2f32.powf(-12.0 / 1200.0)).expect("A4 minus 12 cents");
        assert!((flat.cents + 12.0).abs() < 0.5, "{}", flat.cents);
    }

    #[test]
    fn reads_a_low_e_string() {
        let estimate = estimate(&sine(82.4069, 44_100.0, 0.3), 44_100.0);
        let frequency = estimate.frequency.expect("a pitch");
        assert!((frequency - 82.4069).abs() < 0.5, "{frequency}");
        let note = estimate.note.expect("a note");
        assert_eq!(note.name, "E");
        assert_eq!(note.octave, 2);
    }

    #[test]
    fn silence_is_not_a_note() {
        let estimate = estimate(&vec![0.0; 8192], 44_100.0);
        assert_eq!(estimate.frequency, None);
        assert_eq!(estimate.note, None);
    }

    #[test]
    fn tuning_presets_name_their_open_strings() {
        let standard = Tuning::STANDARD.string_names();
        assert_eq!(standard, ["E2", "A2", "D3", "G3", "B3", "E4"]);

        let drop_d = TUNINGS
            .iter()
            .find(|tuning| tuning.name == "Drop D")
            .expect("Drop D");
        assert_eq!(drop_d.string_names(), ["D2", "A2", "D3", "G3", "B3", "E4"]);
        assert!((drop_d.frequencies()[0] - 73.4162).abs() < 0.01);

        let flat = TUNINGS
            .iter()
            .find(|tuning| tuning.name == "Half Step Down")
            .expect("Half Step Down");
        assert_eq!(
            flat.string_names(),
            ["D#2", "G#2", "C#3", "F#3", "A#3", "D#4"]
        );

        // Every offered string must sit inside the detector's YIN range.
        for tuning in TUNINGS {
            for frequency in tuning.frequencies() {
                assert!(
                    (MIN_FREQ..=MAX_FREQ).contains(&frequency),
                    "{} has {frequency} Hz outside the detector range",
                    tuning.name
                );
            }
        }
    }

    #[test]
    fn tracker_tracks_the_selected_tuning() {
        let drop_d = TUNINGS
            .iter()
            .find(|tuning| tuning.name == "Drop D")
            .copied()
            .expect("Drop D");
        let sample_rate = 44_100.0;
        let mut tracker = PitchTracker::with_tuning(sample_rate, drop_d);
        let samples = sine(drop_d.frequencies()[0], sample_rate, 0.6);
        let mut last = None;
        for sample in samples {
            if let Some(analysis) = tracker.push(sample) {
                last = Some(analysis);
            }
        }
        let analysis = last.expect("an analysis");
        let low = analysis.strings[0];
        assert!(low.active, "the low D should be sounding");
        assert!(low.cents.abs() < 3.0, "low D read {:.1} cents", low.cents);

        tracker.set_tuning(Tuning::STANDARD);
        assert_eq!(tracker.tuning(), Tuning::STANDARD);
    }
}
