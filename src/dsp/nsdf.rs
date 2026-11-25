//! Normalised square difference function, the core of the McLeod Pitch Method. Used two ways:
//! a full MPM search to find a new note, and a cheap search near the current pitch.

const KEY_MAX_RATIO: f32 = 0.9; // MPM: first key maximum within this of the best wins
const MIN_KEY_MAX: f32 = 0.3; // below this the window is not periodic at all
const NEAR_RATIO: f32 = 1.26; // restricted search spans +-4 semitones
const MIN_NEAR_WINDOW_S: f32 = 0.008;
const SUBHARMONIC_RATIO: f32 = 0.9;
const MIN_ENERGY: f64 = 1e-12;
const MAX_KEYS: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PitchEstimate {
    /// 0 = no pitch found.
    pub hz: f32,
    /// 0..1, how periodic the window is.
    pub clarity: f32,
}

impl PitchEstimate {
    pub fn valid(&self) -> bool {
        self.hz > 0.0
    }
}

/// Search range at the (decimated) analysis rate.
#[derive(Clone, Copy, Debug)]
pub struct DetectorRange {
    pub sample_rate: f32,
    pub min_hz: f32,
    pub max_hz: f32,
}

impl DetectorRange {
    pub fn tau_min(&self) -> usize {
        ((self.sample_rate / self.max_hz).floor() as usize).max(2)
    }
    pub fn tau_max(&self) -> usize {
        (self.sample_rate / self.min_hz).ceil() as usize
    }
    /// Integration window: 1.5 periods of the lowest note.
    pub fn window(&self) -> usize {
        self.tau_max() * 3 / 2
    }
    pub fn required_samples(&self) -> usize {
        self.window() + self.tau_max() + 1
    }
}

/// Sub-sample position of a peak from three neighbouring values, in -0.5..0.5.
pub fn parabolic_offset(before: f32, mid: f32, after: f32) -> f32 {
    let curvature = before - 2.0 * mid + after;
    if curvature.abs() < 1e-12 {
        return 0.0;
    }
    (0.5 * (before - after) / curvature).clamp(-0.5, 0.5)
}

struct NearSpan {
    tau_lo: usize,
    tau_hi: usize,
    window: usize,
}

pub struct NsdfDetector {
    range: DetectorRange,
    /// nsdf[i] holds lag tau_lo + i of the last compute().
    nsdf: Vec<f32>,
}

impl NsdfDetector {
    pub fn new(range: DetectorRange) -> Self {
        Self { range, nsdf: vec![0.0; range.tau_max() + 2] }
    }

    pub fn required_samples(&self) -> usize {
        self.range.required_samples()
    }

    fn compute(&mut self, x: &[f32], window: usize, tau_lo: usize, tau_hi: usize) {
        let mut energy_head = 0.0f64;
        let mut energy_lagged = 0.0f64;
        for j in 0..window {
            energy_head += x[j] as f64 * x[j] as f64;
            energy_lagged += x[j + tau_lo] as f64 * x[j + tau_lo] as f64;
        }
        let head = &x[..window];
        for tau in tau_lo..=tau_hi {
            let lagged = &x[tau..tau + window];
            let acf: f32 = head.iter().zip(lagged).map(|(a, b)| a * b).sum();
            let norm = energy_head + energy_lagged;
            self.nsdf[tau - tau_lo] = if norm > MIN_ENERGY { (2.0 * acf as f64 / norm) as f32 } else { 0.0 };
            if tau < tau_hi {
                // Slide the lagged window by one sample instead of re-summing it.
                let entering = x[tau + window] as f64;
                let leaving = x[tau] as f64;
                energy_lagged += entering * entering - leaving * leaving;
            }
        }
    }

    /// Full MPM search over `x` (oldest first). Fewer than required_samples() shrinks the lag
    /// range to n / 2, which lets a new note lock before a full window exists.
    pub fn estimate(&mut self, x: &[f32]) -> PitchEstimate {
        let n = x.len();
        let tau_min = self.range.tau_min();
        let tau_max = self.range.tau_max().min(n.saturating_sub(1) / 2);
        if tau_max <= tau_min + 2 {
            return PitchEstimate::default();
        }
        let window = n - tau_max - 1;
        self.compute(x, window, 0, tau_max);
        let nsdf = &self.nsdf;

        // Skip the lobe around lag 0, then keep the highest local maximum of each positive lobe.
        let mut tau = 1;
        while tau < tau_max && nsdf[tau] > 0.0 {
            tau += 1;
        }
        let mut keys = [0usize; MAX_KEYS];
        let mut key_count = 0;
        let mut best_key = 0.0f32;
        while tau < tau_max {
            while tau < tau_max && nsdf[tau] <= 0.0 {
                tau += 1;
            }
            let mut peak: Option<usize> = None;
            while tau < tau_max && nsdf[tau] > 0.0 {
                let local_max = nsdf[tau] >= nsdf[tau - 1] && nsdf[tau] > nsdf[tau + 1];
                if local_max && peak.is_none_or(|p| nsdf[tau] > nsdf[p]) {
                    peak = Some(tau);
                }
                tau += 1;
            }
            if let Some(p) = peak
                && p >= tau_min
                && key_count < MAX_KEYS
            {
                keys[key_count] = p;
                key_count += 1;
                best_key = best_key.max(nsdf[p]);
            }
        }
        if best_key < MIN_KEY_MAX {
            return PitchEstimate::default();
        }
        let pick = keys[..key_count]
            .iter()
            .copied()
            .find(|&k| nsdf[k] >= KEY_MAX_RATIO * best_key)
            .unwrap_or(keys[0]);
        let offset = parabolic_offset(nsdf[pick - 1], nsdf[pick], nsdf[pick + 1]);
        PitchEstimate { hz: self.range.sample_rate / (pick as f32 + offset), clarity: nsdf[pick].min(1.0) }
    }

    fn near_span(&self, hint_hz: f32) -> NearSpan {
        let tau = self.range.sample_rate / hint_hz;
        let tau_lo = ((tau / NEAR_RATIO).floor() as usize).max(1);
        let tau_hi = ((tau * NEAR_RATIO).ceil() as usize).min(self.range.tau_max());
        let min_window = (MIN_NEAR_WINDOW_S * self.range.sample_rate) as usize;
        let window = (2 * tau_hi).clamp(min_window, min_window.max(self.range.window()));
        NearSpan { tau_lo, tau_hi, window }
    }

    /// Samples estimate_near() reads for this pitch (for latency reporting).
    pub fn samples_used_near(&self, hint_hz: f32) -> usize {
        let span = self.near_span(hint_hz);
        span.window + span.tau_hi + 1
    }

    /// Search within a few semitones of a known pitch, on a window sized to that pitch.
    /// @param history  decimated samples, newest last
    /// @param avail    valid samples at the end of history
    /// @param hint_hz  the current pitch
    /// @return no estimate when the peak sits on the range edge or when half the period fits
    ///         equally well (locked an octave too low)
    pub fn estimate_near(&mut self, history: &[f32], avail: usize, hint_hz: f32) -> PitchEstimate {
        let span = self.near_span(hint_hz);
        let needed = span.window + span.tau_hi + 1;
        if span.tau_hi < span.tau_lo + 2 || needed > avail || needed > history.len() {
            return PitchEstimate::default();
        }
        let x = &history[history.len() - needed..];
        self.compute(x, span.window, span.tau_lo, span.tau_hi);

        let count = span.tau_hi - span.tau_lo + 1;
        let mut peak = 0;
        for i in 1..count {
            if self.nsdf[i] > self.nsdf[peak] {
                peak = i;
            }
        }
        if peak == 0 || peak == count - 1 {
            return PitchEstimate::default(); // true peak is outside the range
        }
        let clarity = self.nsdf[peak];
        let offset = parabolic_offset(self.nsdf[peak - 1], self.nsdf[peak], self.nsdf[peak + 1]);
        let tau = (span.tau_lo + peak) as f32 + offset;

        // If half the period matches as well as the full period, the lock is an octave too low.
        let half = (tau * 0.5).round() as usize;
        if half > self.range.tau_min() {
            self.compute(x, span.window, half - 1, half + 1);
            let half_clarity = self.nsdf[0].max(self.nsdf[1]).max(self.nsdf[2]);
            if half_clarity > SUBHARMONIC_RATIO * clarity {
                return PitchEstimate::default();
            }
        }
        PitchEstimate { hz: self.range.sample_rate / tau, clarity: clarity.min(1.0) }
    }
}
