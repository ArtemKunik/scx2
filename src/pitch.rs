//! Monophonic pitch detection for the phone tuner.
//!
//! The desktop tuner streams a preallocated YIN tracker from its audio
//! callback (`src/tuner.rs`). Android records in fixed blocks, so this module
//! offers the same estimate as a pure function over one window; the constants
//! and the note mapping match the desktop one.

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
    let slice = &samples[samples.len() - window..];

    // Remove DC before both RMS and pitch analysis. The amp's USB output can
    // carry a small offset, which biases the difference function.
    let mean = slice.iter().sum::<f32>() / window as f32;
    let work: Vec<f32> = slice.iter().map(|sample| sample - mean).collect();
    let level = (work.iter().map(|sample| sample * sample).sum::<f32>() / window as f32).sqrt();
    let frequency = if level >= SILENCE {
        yin(&work, sample_rate)
    } else {
        None
    };
    Estimate {
        frequency,
        level,
        note: frequency.and_then(note_for),
    }
}

fn yin(work: &[f32], sample_rate: f32) -> Option<f32> {
    let min_lag = ((sample_rate / MAX_FREQ).floor() as usize).max(1);
    let max_lag = ((sample_rate / MIN_FREQ).ceil() as usize).clamp(min_lag + 1, work.len() / 2);
    let compare = work.len().saturating_sub(max_lag);
    if compare < min_lag * 2 {
        return None;
    }

    let mut difference = vec![0.0f32; max_lag + 2];
    for tau in 1..=max_lag {
        let mut sum = 0.0;
        for index in 0..compare {
            let delta = work[index] - work[index + tau];
            sum += delta * delta;
        }
        difference[tau] = sum;
    }

    let mut cumulative = vec![0.0f32; max_lag + 2];
    cumulative[0] = 1.0;
    let mut running = 0.0;
    for tau in 1..=max_lag {
        running += difference[tau];
        cumulative[tau] = if running > 0.0 {
            difference[tau] * tau as f32 / running
        } else {
            1.0
        };
    }

    let mut tau = min_lag;
    while tau <= max_lag {
        if cumulative[tau] < YIN_THRESHOLD {
            while tau + 1 <= max_lag && cumulative[tau + 1] < cumulative[tau] {
                tau += 1;
            }
            let period = tau as f32 + parabolic_offset(&cumulative, tau);
            if period > 0.0 {
                return Some(sample_rate / period);
            }
            return None;
        }
        tau += 1;
    }
    None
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
}
