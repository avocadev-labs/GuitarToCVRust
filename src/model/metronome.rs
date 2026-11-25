//! Metronome tempo logic: tap tempo and arrow-key steps. The click itself is audio::click.

use crate::config::{BPM_RANGE, TAP_RESET_SECONDS};

const MAX_TAPS: usize = 8;

/// Averages the intervals of recent taps; a pause longer than TAP_RESET_SECONDS starts over.
#[derive(Default)]
pub struct TapTempo {
    taps: Vec<f64>,
}

impl TapTempo {
    /// Records a tap.
    /// @param now_s  a monotonic time in seconds
    /// @return the new tempo once there are two taps, clamped to BPM_RANGE
    pub fn tap(&mut self, now_s: f64) -> Option<f32> {
        if self.taps.last().is_some_and(|&last| now_s - last > TAP_RESET_SECONDS) {
            self.taps.clear();
        }
        self.taps.push(now_s);
        if self.taps.len() > MAX_TAPS {
            self.taps.remove(0);
        }
        let (first, last) = (self.taps.first()?, self.taps.last()?);
        let intervals = self.taps.len() - 1;
        if intervals == 0 {
            return None;
        }
        let beat = (last - first) / intervals as f64;
        Some(clamp_bpm((60.0 / beat) as f32))
    }
}

pub fn clamp_bpm(bpm: f32) -> f32 {
    bpm.round().clamp(BPM_RANGE.0, BPM_RANGE.1)
}
