//! Input conditioning: DC blocker, anti-alias low-pass, decimation and a sliding history of
//! decimated samples. Allocation-free after construction.

use std::f64::consts::PI;

const DC_BLOCK_HZ: f64 = 30.0;
// Guitar fundamentals end near 1.3 kHz; 6 kHz keeps enough harmonics for a sharp correlation
// peak and is well down at the Nyquist of the decimated rate.
const LOWPASS_HZ: f64 = 6000.0;
const MAX_LOWPASS_OF_NYQUIST: f64 = 0.9;
// Q values of a 4th-order Butterworth split into two biquads.
const BUTTERWORTH_Q1: f64 = 0.541_196_1;
const BUTTERWORTH_Q2: f64 = 1.306_562_96;

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    fn lowpass(sample_rate: f64, cutoff_hz: f64, q: f64) -> Self {
        let w0 = 2.0 * PI * cutoff_hz / sample_rate;
        let alpha = w0.sin() / (2.0 * q);
        let cosw = w0.cos();
        let a0 = 1.0 + alpha;
        let b0 = ((1.0 - cosw) * 0.5 / a0) as f32;
        Self {
            b0,
            b1: ((1.0 - cosw) / a0) as f32,
            b2: b0,
            a1: (-2.0 * cosw / a0) as f32,
            a2: ((1.0 - alpha) / a0) as f32,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

pub struct FrontEnd {
    decimation: usize,
    decimated_rate: f32,
    dc_coeff: f32,
    dc_state: f32,
    lowpass_a: Biquad,
    lowpass_b: Biquad,
    phase: usize,
    filled: usize,
    last_produced: usize,
    history: Vec<f32>,
    conditioned: Vec<f32>,
    fresh: Vec<f32>,
}

impl FrontEnd {
    /// @param sample_rate  input rate in Hz
    /// @param decimation   keep one sample in this many (1 = none)
    /// @param history_len  decimated samples kept for analysis
    /// @param max_block    largest block push() will be given (sizes the scratch buffers)
    pub fn new(sample_rate: f64, decimation: usize, history_len: usize, max_block: usize) -> Self {
        let decimation = decimation.max(1);
        let decimated_rate = (sample_rate / decimation as f64) as f32;
        let cutoff = LOWPASS_HZ.min(MAX_LOWPASS_OF_NYQUIST * 0.5 * decimated_rate as f64);
        Self {
            decimation,
            decimated_rate,
            dc_coeff: (1.0 - (-2.0 * PI * DC_BLOCK_HZ / sample_rate).exp()) as f32,
            dc_state: 0.0,
            lowpass_a: Biquad::lowpass(sample_rate, cutoff, BUTTERWORTH_Q1),
            lowpass_b: Biquad::lowpass(sample_rate, cutoff, BUTTERWORTH_Q2),
            phase: 0,
            filled: 0,
            last_produced: 0,
            history: vec![0.0; history_len],
            conditioned: Vec::with_capacity(max_block),
            fresh: Vec::with_capacity(max_block),
        }
    }

    /// Feeds one block of mono input. Blocks longer than `max_block` are truncated so the
    /// scratch buffers never grow on the audio thread.
    pub fn push(&mut self, input: &[f32]) {
        let input = &input[..input.len().min(self.conditioned.capacity())];
        self.conditioned.clear();
        self.fresh.clear();
        for &x in input {
            self.dc_state += self.dc_coeff * (x - self.dc_state);
            let sample = x - self.dc_state;
            self.conditioned.push(sample);
            let filtered = self.lowpass_b.process(self.lowpass_a.process(sample));
            self.phase += 1;
            if self.phase >= self.decimation {
                self.phase = 0;
                self.fresh.push(filtered);
            }
        }
        let total = self.history.len();
        let count = self.fresh.len().min(total);
        self.history.copy_within(count.., 0);
        let fresh_start = self.fresh.len() - count;
        self.history[total - count..].copy_from_slice(&self.fresh[fresh_start..]);
        self.filled = (self.filled + count).min(total);
        self.last_produced = count;
    }

    /// Clears the filters and the history. Allocation-free.
    pub fn reset(&mut self) {
        self.dc_state = 0.0;
        for filter in [&mut self.lowpass_a, &mut self.lowpass_b] {
            filter.z1 = 0.0;
            filter.z2 = 0.0;
        }
        self.phase = 0;
        self.filled = 0;
        self.last_produced = 0;
        self.history.fill(0.0);
        self.conditioned.clear();
        self.fresh.clear();
    }

    /// DC-blocked, full-rate samples of the last push() (for envelope following).
    pub fn conditioned(&self) -> &[f32] {
        &self.conditioned
    }

    /// The whole decimated history, newest sample last.
    pub fn history(&self) -> &[f32] {
        &self.history
    }

    /// Decimated samples valid at the end of history().
    pub fn available(&self) -> usize {
        self.filled
    }

    /// Decimated samples produced by the last push().
    pub fn last_produced(&self) -> usize {
        self.last_produced
    }

    pub fn decimated_rate(&self) -> f32 {
        self.decimated_rate
    }
}
