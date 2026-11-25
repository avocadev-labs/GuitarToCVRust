//! Tuner-grade measurement of a string's fundamental. Periodicity trackers (the CV path) are
//! pulled sharp by inharmonic strings, so the tuner refines the tracker's estimate to the exact
//! frequency of the first partial's spectral peak over a long Hann window. The CV path does not
//! use it.

use std::f64::consts::PI;

const TARGET_RATE: f64 = 2000.0; // open-string fundamentals stay below 400 Hz
const LOWPASS_HZ: f64 = 500.0; // 4 one-pole stages: -24 dB/oct before decimation
const BUFFER_SECONDS: f64 = 1.0;
const PERIODS: f64 = 16.0; // window length in periods of the fundamental
const MIN_WINDOW_S: f64 = 0.15;
const MAX_WINDOW_S: f64 = 0.6;
const COARSE_SPAN_CENTS: f64 = 40.0;
const COARSE_STEP_CENTS: f64 = 10.0;
const FINE_STEP_CENTS: f64 = 1.0; // the parabola then places the peak to a fraction of this
const ATTACK_SKIP_S: f64 = 0.04; // pick transient: noisy and often sharp

fn cents_to_ratio(cents: f64) -> f64 {
    (cents / 1200.0).exp2()
}

pub struct FundamentalMeter {
    rate: f64,
    factor: usize,
    phase: usize,
    lowpass: [f32; 4],
    lowpass_coefficient: f32,
    ring: Vec<f32>,
    hann: Vec<f32>,
    segment: Vec<f32>,
    hann_length: usize,
    write: usize,
    filled: usize,
    skip_attack: usize,
}

impl FundamentalMeter {
    /// @param input_rate  sample rate of the samples given to push()
    pub fn new(input_rate: f64) -> Self {
        let factor = ((input_rate / TARGET_RATE).round() as usize).max(1);
        let rate = input_rate / factor as f64;
        let size = (BUFFER_SECONDS * rate) as usize;
        Self {
            rate,
            factor,
            phase: 0,
            lowpass: [0.0; 4],
            lowpass_coefficient: (1.0 - (-2.0 * PI * LOWPASS_HZ / input_rate).exp()) as f32,
            ring: vec![0.0; size],
            hann: vec![0.0; size],
            segment: vec![0.0; size],
            hann_length: 0,
            write: 0,
            filled: 0,
            skip_attack: 0,
        }
    }

    /// Low-passes, decimates and stores input samples. Allocation-free.
    pub fn push(&mut self, input: &[f32]) {
        for &sample in input {
            let mut x = sample;
            for stage in &mut self.lowpass {
                *stage += self.lowpass_coefficient * (x - *stage);
                x = *stage;
            }
            self.phase += 1;
            if self.phase < self.factor {
                continue;
            }
            self.phase = 0;
            if self.skip_attack > 0 {
                self.skip_attack -= 1;
                continue;
            }
            self.ring[self.write] = x;
            self.write = (self.write + 1) % self.ring.len();
            self.filled = (self.filled + 1).min(self.ring.len());
        }
    }

    /// Starts a new note: windows never reach back past this point, and the attack is skipped.
    pub fn restart(&mut self) {
        self.filled = 0;
        self.skip_attack = (ATTACK_SKIP_S * self.rate) as usize;
    }

    /// Magnitude of the windowed segment's spectrum at `hz` (one DTFT bin, any frequency).
    fn magnitude_at(&self, hz: f64, length: usize) -> f64 {
        // Rotating phasor instead of sin/cos per sample.
        let step = 2.0 * PI * hz / self.rate;
        let (sin_step, cos_step) = step.sin_cos();
        let (mut re, mut im, mut c, mut s) = (0.0f64, 0.0f64, 1.0f64, 0.0f64);
        for &x in &self.segment[..length] {
            let x = x as f64;
            re += x * c;
            im -= x * s;
            let next = c * cos_step - s * sin_step;
            s = s * cos_step + c * sin_step;
            c = next;
        }
        (re * re + im * im).sqrt()
    }

    fn peak_near(&self, hz: f64, span_cents: f64, step_cents: f64, length: usize) -> f64 {
        let steps = (span_cents / step_cents) as i32;
        let (mut best_cents, mut best) = (0.0, -1.0);
        for k in -steps..=steps {
            let magnitude = self.magnitude_at(hz * cents_to_ratio(k as f64 * step_cents), length);
            if magnitude > best {
                best = magnitude;
                best_cents = k as f64 * step_cents;
            }
        }
        let below = self.magnitude_at(hz * cents_to_ratio(best_cents - step_cents), length);
        let above = self.magnitude_at(hz * cents_to_ratio(best_cents + step_cents), length);
        // Parabola through the log magnitudes places the peak between grid points.
        let (a, b, c) = ((below + 1e-12).ln(), (best + 1e-12).ln(), (above + 1e-12).ln());
        let denominator = a - 2.0 * b + c;
        let offset = if denominator < 0.0 { (0.5 * (a - c) / denominator).clamp(-0.5, 0.5) } else { 0.0 };
        hz * cents_to_ratio(best_cents + offset * step_cents)
    }

    /// @param estimate_hz  the tracker's pitch, within about 40 cents of the fundamental
    /// @return the first partial's frequency in Hz, or 0 when the buffer is too short for it
    pub fn measure(&mut self, estimate_hz: f32) -> f32 {
        if estimate_hz <= 0.0 {
            return 0.0;
        }
        let window_s = (PERIODS / estimate_hz as f64).clamp(MIN_WINDOW_S, MAX_WINDOW_S);
        let length = (window_s * self.rate) as usize;
        if length > self.filled || length < 2 {
            return 0.0;
        }
        if length != self.hann_length {
            for (i, w) in self.hann[..length].iter_mut().enumerate() {
                *w = (0.5 - 0.5 * (2.0 * PI * i as f64 / (length - 1) as f64).cos()) as f32;
            }
            self.hann_length = length;
        }
        // Window the newest `length` samples once into a straight buffer for the trials.
        let size = self.ring.len();
        let start = (self.write + size - length) % size;
        for i in 0..length {
            self.segment[i] = self.hann[i] * self.ring[(start + i) % size];
        }
        let coarse = self.peak_near(estimate_hz as f64, COARSE_SPAN_CENTS, COARSE_STEP_CENTS, length);
        self.peak_near(coarse, COARSE_STEP_CENTS, FINE_STEP_CENTS, length) as f32
    }
}
