//! Tuner modes (Guitar 6 / Bass 4 / Bass 5). The mode is the single source of truth for the
//! engine's pitch range: guitar range for Guitar 6, the wide bass range (28 Hz up) for basses.

use serde::{Deserialize, Serialize};

use super::notes::{cents_between, midi_hz};
use crate::config::Instrument;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TunerMode {
    #[default]
    Guitar6,
    Bass4,
    Bass5,
}

pub const TUNER_MODES: [TunerMode; 3] = [TunerMode::Guitar6, TunerMode::Bass4, TunerMode::Bass5];

impl TunerMode {
    pub fn name(self) -> &'static str {
        match self {
            TunerMode::Guitar6 => "Guitar 6",
            TunerMode::Bass4 => "Bass 4",
            TunerMode::Bass5 => "Bass 5",
        }
    }

    /// Standard tuning as MIDI notes, low string first.
    pub fn strings(self) -> &'static [i32] {
        match self {
            TunerMode::Guitar6 => &[40, 45, 50, 55, 59, 64], // E2 A2 D3 G3 B3 E4
            TunerMode::Bass4 => &[28, 33, 38, 43],           // E1 A1 D2 G2
            TunerMode::Bass5 => &[23, 28, 33, 38, 43],       // B0 E1 A1 D2 G2
        }
    }

    pub fn instrument(self) -> Instrument {
        match self {
            TunerMode::Guitar6 => Instrument::Guitar,
            TunerMode::Bass4 | TunerMode::Bass5 => Instrument::Bass,
        }
    }
}

/// @return index of the string closest to `hz` (in cents), or None for no pitch
pub fn nearest_string(mode: TunerMode, hz: f32) -> Option<usize> {
    if hz <= 0.0 {
        return None;
    }
    mode.strings()
        .iter()
        .map(|&midi| cents_between(hz, midi_hz(midi)).abs())
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}
