//! Synthetic plucked-string signals with a known pitch at every sample (port of the Pi
//! engine's engine/testsignal.*). A stand-in for a guitar, not a model of one: results on it do
//! not prove real-guitar tracking.
#![allow(dead_code)]

use std::f64::consts::PI;

use guitar_to_cv::config::{EngineConfig, HOP};
use guitar_to_cv::dsp::tracker::{Tracker, TrackerOutput};

const MAX_HARMONICS: i32 = 12;
const MAX_HARMONIC_HZ: f64 = 8000.0;
const INHARMONICITY: f64 = 1e-4; // stiffness coefficient B of a wound string
const BASE_DECAY_PER_S: f64 = 1.2;
const EXTRA_DECAY_PER_HARMONIC: f64 = 0.5;
const ATTACK_NOISE_S: f64 = 0.003;
const ATTACK_NOISE_LEVEL: f64 = 0.3;
const RELEASE_S: f64 = 0.015;

pub type Curve = Box<dyn Fn(f64) -> f64>;

pub struct Pluck {
    pub start_s: f64,
    pub duration_s: f64,
    pub hz_at: Curve,
    pub amplitude: f32,
    /// < 1 weakens the fundamental against the harmonics.
    pub fundamental_weight: f32,
}

pub fn pluck(start_s: f64, duration_s: f64, hz_at: Curve) -> Pluck {
    Pluck { start_s, duration_s, hz_at, amplitude: 0.5, fundamental_weight: 1.0 }
}

pub fn pluck_at(start_s: f64, duration_s: f64, hz_at: Curve, amplitude: f32) -> Pluck {
    Pluck { amplitude, ..pluck(start_s, duration_s, hz_at) }
}

pub fn pluck_weak(start_s: f64, duration_s: f64, hz_at: Curve, amplitude: f32, weight: f32) -> Pluck {
    Pluck { amplitude, fundamental_weight: weight, ..pluck(start_s, duration_s, hz_at) }
}

pub struct TestSignal {
    pub sample_rate: f64,
    pub samples: Vec<f32>,
}

fn cents_to_ratio(cents: f64) -> f64 {
    (cents / 1200.0).exp2()
}

pub fn steady(hz: f64) -> Curve {
    Box::new(move |_| hz)
}

pub fn vibrato(hz: f64, rate_hz: f64, depth_cents: f64) -> Curve {
    Box::new(move |t| hz * cents_to_ratio(depth_cents * (2.0 * PI * rate_hz * t).sin()))
}

/// Holds, glides by `cents` between start_s and end_s, then holds.
pub fn bend(hz: f64, cents: f64, start_s: f64, end_s: f64) -> Curve {
    Box::new(move |t| hz * cents_to_ratio(cents * ((t - start_s) / (end_s - start_s)).clamp(0.0, 1.0)))
}

/// Deterministic white noise in -1..1 (xorshift32).
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f64 / u32::MAX as f64 * 2.0 - 1.0
    }
}

/// Renders plucked notes: decaying harmonics, slight inharmonicity, a noise burst per attack.
/// @param noise_db  added white noise in dBFS (below -150 = none)
pub fn render(sample_rate: f64, total_s: f64, plucks: &[Pluck], noise_db: f32) -> TestSignal {
    let total = (total_s * sample_rate) as usize;
    let mut samples = vec![0.0f32; total];
    let mut noise = Noise(0x9E37_79B9);
    for p in plucks {
        let first = (p.start_s * sample_rate) as usize;
        let count = (p.duration_s * sample_rate) as usize;
        let mut phase = 0.0;
        for i in 0..count.min(total.saturating_sub(first)) {
            let t = i as f64 / sample_rate;
            let hz = (p.hz_at)(t);
            phase += 2.0 * PI * hz / sample_rate;
            let mut value = 0.0;
            for k in 1..=MAX_HARMONICS {
                let kf = k as f64;
                let stretch = (1.0 + INHARMONICITY * kf * kf).sqrt();
                if kf * hz * stretch > MAX_HARMONIC_HZ {
                    break;
                }
                let weight = if k == 1 { p.fundamental_weight as f64 } else { 1.0 } / kf;
                let decay = (-t * (BASE_DECAY_PER_S + EXTRA_DECAY_PER_HARMONIC * kf)).exp();
                value += weight * decay * (kf * stretch * phase).sin();
            }
            if t < ATTACK_NOISE_S {
                value += ATTACK_NOISE_LEVEL * noise.next() * (1.0 - t / ATTACK_NOISE_S);
            }
            let release = ((p.duration_s - t) / RELEASE_S).min(1.0);
            samples[first + i] += (p.amplitude as f64 * release * value) as f32;
        }
    }
    if noise_db > -150.0 {
        let level = 10f64.powf(noise_db as f64 / 20.0) * 3f64.sqrt(); // rms -> uniform peak
        for s in &mut samples {
            *s += (level * noise.next()) as f32;
        }
    }
    TestSignal { sample_rate, samples }
}

pub fn render_clean(sample_rate: f64, total_s: f64, plucks: &[Pluck]) -> TestSignal {
    render(sample_rate, total_s, plucks, -200.0)
}

pub struct Run {
    pub frames: Vec<TrackerOutput>,
    pub hop_s: f64,
}

impl Run {
    pub fn at(&self, seconds: f64) -> &TrackerOutput {
        &self.frames[(seconds / self.hop_s) as usize]
    }
    pub fn index(&self, seconds: f64) -> usize {
        (seconds / self.hop_s) as usize
    }
    pub fn onsets(&self) -> usize {
        self.frames.iter().filter(|f| f.onset).count()
    }
}

/// Tracks a signal hop by hop with the given configuration (sample rate taken from the signal).
pub fn track(signal: &TestSignal, cfg: &EngineConfig) -> Run {
    let cfg = EngineConfig { sample_rate: signal.sample_rate, ..*cfg };
    let mut tracker = Tracker::new(&cfg);
    let frames = signal.samples.as_chunks::<HOP>().0.iter().map(|hop| tracker.process(hop)).collect();
    Run { frames, hop_s: HOP as f64 / cfg.sample_rate }
}

pub fn cents_off(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).log2()
}

pub fn bass() -> EngineConfig {
    let mut cfg = EngineConfig::default();
    cfg.apply_instrument(guitar_to_cv::config::Instrument::Bass);
    cfg
}
