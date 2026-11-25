//! Turns raw audio into a continuous, unquantised pitch plus gate and dynamics. One process()
//! call per hop, no allocation after construction, safe on the audio thread.

use super::frontend::FrontEnd;
use super::nsdf::{DetectorRange, NsdfDetector, PitchEstimate};
use crate::config::{EngineConfig, OCTAVE_JUMP_SEMITONES};

const ENV_ATTACK_MS: f32 = 0.5;
const ENV_RELEASE_MS: f32 = 30.0;
const ENV_AVERAGE_MS: f32 = 25.0;
const ONSET_REFRACTORY_MS: f32 = 40.0; // ignore re-triggers inside one attack
const ONSET_SETTLE_MS: f32 = 50.0; // after an attack: full searches, no octave guard
const VELOCITY_WINDOW_MS: f32 = 10.0; // attack peak is measured over this window
const SAME_NOTE_SEMITONES: f32 = 0.5; // tolerance between confirming estimates
const ONSET_PREROLL_MS: f32 = 2.0; // samples kept from before the attack
const SILENCE_DB: f32 = -120.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackerOutput {
    /// Smoothed continuous pitch; holds the last valid value.
    pub hz: f32,
    /// This hop's unsmoothed estimate, 0 when none.
    pub raw_hz: f32,
    /// 0..1 confidence of this hop's estimate.
    pub clarity: f32,
    pub gate: bool,
    /// True on the hop a pick attack was detected.
    pub onset: bool,
    /// Input peak envelope, dBFS.
    pub env_db: f32,
    /// Smoothed envelope used for the expression CV.
    pub expr_db: f32,
    /// 0..1 peak level of the last pick attack.
    pub velocity: f32,
    /// Age of the centre of the analysis window.
    pub analysis_latency_ms: f32,
}

impl Default for TrackerOutput {
    fn default() -> Self {
        Self {
            hz: 0.0,
            raw_hz: 0.0,
            clarity: 0.0,
            gate: false,
            onset: false,
            env_db: SILENCE_DB,
            expr_db: SILENCE_DB,
            velocity: 0.0,
            analysis_latency_ms: 0.0,
        }
    }
}

pub fn to_db(linear: f32) -> f32 {
    if linear > 1e-6 { 20.0 * linear.log10() } else { SILENCE_DB }
}

fn semitones_between(hz_a: f32, hz_b: f32) -> f32 {
    12.0 * (hz_a / hz_b).log2()
}

fn one_pole(time_ms: f32, step_ms: f32) -> f32 {
    if time_ms > 0.0 { 1.0 - (-step_ms / time_ms).exp() } else { 1.0 }
}

/// Tracking state that a reset() returns to its defaults.
#[derive(Clone, Copy)]
struct State {
    env_peak: f32,
    env_average: f32,
    env_db: f32,
    expr_db: f32,
    velocity_peak: f32,
    velocity: f32,
    locked: bool,
    gate: bool,
    last_raw_hz: f32,
    smoothed_semitones: f32,
    output_hz: f32,
    candidate_hz: f32,
    confirm_count: u32,
    pending_hz: f32,
    pending_ms: f32,
    dropout_ms: f32,
    below_ms: f32,
    since_onset_ms: f32,
    samples_since_onset: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            env_peak: 0.0,
            env_average: 0.0,
            env_db: SILENCE_DB,
            expr_db: SILENCE_DB,
            velocity_peak: 0.0,
            velocity: 0.0,
            locked: false,
            gate: false,
            last_raw_hz: 0.0,
            smoothed_semitones: 0.0,
            output_hz: 0.0,
            candidate_hz: 0.0,
            confirm_count: 0,
            pending_hz: 0.0,
            pending_ms: 0.0,
            dropout_ms: 0.0,
            below_ms: 0.0,
            since_onset_ms: 1e9,
            samples_since_onset: 0,
        }
    }
}

pub struct Tracker {
    cfg: EngineConfig,
    range: DetectorRange,
    front: FrontEnd,
    nsdf: NsdfDetector,
    s: State,
}

impl Tracker {
    /// @param config  structural fields (rate, hop, decimation, range) are fixed from here on
    pub fn new(config: &EngineConfig) -> Self {
        let range = DetectorRange {
            sample_rate: (config.sample_rate / config.decimation.max(1) as f64) as f32,
            min_hz: config.min_hz,
            max_hz: config.max_hz,
        };
        Self {
            cfg: *config,
            range,
            front: FrontEnd::new(
                config.sample_rate,
                config.decimation,
                range.required_samples(),
                config.hop * 8,
            ),
            nsdf: NsdfDetector::new(range),
            s: State::default(),
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.cfg
    }

    /// Takes the live parameters of `live`; the structural ones stay as built.
    pub fn set_live(&mut self, live: &EngineConfig) {
        self.cfg.take_live(live);
    }

    /// Forgets the note in progress (used when switching instrument). Allocation-free.
    pub fn reset(&mut self) {
        self.front.reset();
        self.s = State::default();
    }

    fn normalised_level(&self, db: f32) -> f32 {
        ((db - self.cfg.expr_floor_db) / -self.cfg.expr_floor_db).clamp(0.0, 1.0)
    }

    fn follow_envelope(&mut self, hop_ms: f32) {
        let x = self.front.conditioned();
        if x.is_empty() {
            return;
        }
        let sample_ms = hop_ms / x.len() as f32;
        let attack = one_pole(ENV_ATTACK_MS, sample_ms);
        let release = one_pole(ENV_RELEASE_MS, sample_ms);
        let mut peak = self.s.env_peak;
        for &sample in x {
            let level = sample.abs();
            peak += if level > peak { attack } else { release } * (level - peak);
        }
        self.s.env_peak = peak;
        self.s.env_db = to_db(peak);
        // Expression rises instantly with the envelope and decays smoothly.
        if self.s.env_db > self.s.expr_db {
            self.s.expr_db = self.s.env_db;
        } else {
            self.s.expr_db += one_pole(self.cfg.expr_smoothing_ms, hop_ms) * (self.s.env_db - self.s.expr_db);
        }
    }

    fn detect_onset(&mut self, hop_ms: f32) -> bool {
        let rising = self.s.env_db - to_db(self.s.env_average) > self.cfg.onset_rise_db;
        let onset =
            rising && self.s.env_db > self.cfg.gate_on_db && self.s.since_onset_ms > ONSET_REFRACTORY_MS;
        self.s.env_average += one_pole(ENV_AVERAGE_MS, hop_ms) * (self.s.env_peak - self.s.env_average);
        onset
    }

    /// @return the estimate and the number of samples it read
    fn estimate_pitch(&mut self, settling: bool) -> (PitchEstimate, usize) {
        let avail = self.front.available();
        let history = self.front.history();
        if self.s.locked && !settling {
            let near = self.nsdf.estimate_near(history, avail, self.s.last_raw_hz);
            if near.valid() && near.clarity >= self.cfg.clarity_threshold {
                return (near, self.nsdf.samples_used_near(self.s.last_raw_hz));
            }
        }
        // Right after a pick attack only the samples since the attack are analysed, so the
        // decaying previous note cannot blur the new one.
        let mut n = avail.min(self.nsdf.required_samples());
        if settling {
            let preroll = (ONSET_PREROLL_MS * 0.001 * self.range.sample_rate) as usize;
            n = n.min(self.s.samples_since_onset + preroll);
        }
        let history = self.front.history();
        (self.nsdf.estimate(&history[history.len() - n..]), n)
    }

    fn accept_pitch(&mut self, hz: f32, snap: bool, hop_ms: f32) {
        self.s.last_raw_hz = hz;
        let semitones = semitones_between(hz, self.cfg.ref_hz);
        let step = (semitones - self.s.smoothed_semitones).abs() > self.cfg.snap_semitones;
        if snap || step {
            self.s.smoothed_semitones = semitones;
        } else {
            self.s.smoothed_semitones +=
                one_pole(self.cfg.smoothing_ms, hop_ms) * (semitones - self.s.smoothed_semitones);
        }
        self.s.output_hz = self.cfg.ref_hz * 2f32.powf(self.s.smoothed_semitones / 12.0);
        self.s.dropout_ms = 0.0;
    }

    fn update_lock(&mut self, est: &PitchEstimate, settling: bool, hop_ms: f32) {
        let valid = est.valid() && est.clarity >= self.cfg.clarity_threshold;
        if !valid {
            self.s.confirm_count = 0;
            self.s.pending_ms = 0.0;
            if self.s.locked {
                self.s.dropout_ms += hop_ms;
                if self.s.dropout_ms > self.cfg.dropout_hold_ms {
                    self.s.locked = false;
                }
            }
            return;
        }
        if !self.s.locked {
            let agrees = self.s.confirm_count > 0
                && semitones_between(est.hz, self.s.candidate_hz).abs() < SAME_NOTE_SEMITONES;
            self.s.confirm_count = if agrees { self.s.confirm_count + 1 } else { 1 };
            self.s.candidate_hz = est.hz;
            if self.s.confirm_count >= self.cfg.confirm_hops as u32 {
                self.s.locked = true;
                self.accept_pitch(est.hz, true, hop_ms);
            }
            return;
        }
        let large_jump = semitones_between(est.hz, self.s.last_raw_hz).abs() >= OCTAVE_JUMP_SEMITONES;
        if !large_jump || settling {
            self.s.pending_ms = 0.0;
            self.accept_pitch(est.hz, false, hop_ms);
            return;
        }
        // An octave-sized jump with no pick attack is usually a detector error: hold the
        // current pitch until the new one has persisted.
        let same_pending = self.s.pending_ms > 0.0
            && semitones_between(est.hz, self.s.pending_hz).abs() < SAME_NOTE_SEMITONES;
        self.s.pending_ms = if same_pending { self.s.pending_ms + hop_ms } else { hop_ms };
        self.s.pending_hz = est.hz;
        if self.s.pending_ms >= self.cfg.octave_confirm_ms {
            self.s.pending_ms = 0.0;
            self.accept_pitch(est.hz, true, hop_ms);
        }
    }

    fn update_gate(&mut self, hop_ms: f32) {
        if !self.s.gate {
            self.s.gate = self.s.locked && self.s.env_db > self.cfg.gate_on_db;
            self.s.below_ms = 0.0;
            return;
        }
        let close_db = self.cfg.gate_on_db - self.cfg.gate_hysteresis_db;
        self.s.below_ms = if self.s.env_db < close_db { self.s.below_ms + hop_ms } else { 0.0 };
        if !self.s.locked || self.s.below_ms >= self.cfg.gate_release_ms {
            self.s.gate = false;
        }
    }

    /// Processes one hop of mono input in -1..1.
    /// @return the tracking state after this hop
    pub fn process(&mut self, input: &[f32]) -> TrackerOutput {
        let hop_ms = 1000.0 * input.len() as f32 / self.cfg.sample_rate as f32;
        self.front.push(input);
        self.follow_envelope(hop_ms);

        let mut out = TrackerOutput::default();
        self.s.since_onset_ms += hop_ms;
        self.s.samples_since_onset =
            (self.s.samples_since_onset + self.front.last_produced()).min(self.nsdf.required_samples());
        if self.detect_onset(hop_ms) {
            out.onset = true;
            self.s.since_onset_ms = 0.0;
            self.s.samples_since_onset = self.front.last_produced();
            // A new attack always re-triggers: drop the lock so the gate closes until the new
            // pitch is confirmed.
            self.s.locked = false;
            self.s.confirm_count = 0;
            self.s.pending_ms = 0.0;
            self.s.velocity_peak = 0.0;
        }
        if self.s.since_onset_ms < VELOCITY_WINDOW_MS {
            self.s.velocity_peak = self.s.velocity_peak.max(self.s.env_peak);
            self.s.velocity = self.normalised_level(to_db(self.s.velocity_peak));
        }

        let settling = self.s.since_onset_ms < ONSET_SETTLE_MS;
        let (est, samples_used) = if self.s.env_db > self.cfg.gate_on_db - self.cfg.gate_hysteresis_db {
            self.estimate_pitch(settling)
        } else {
            (PitchEstimate::default(), 0)
        };
        self.update_lock(&est, settling, hop_ms);
        self.update_gate(hop_ms);

        out.hz = self.s.output_hz;
        out.raw_hz = est.hz;
        out.clarity = est.clarity;
        out.gate = self.s.gate;
        out.env_db = self.s.env_db;
        out.expr_db = self.s.expr_db;
        out.velocity = self.s.velocity;
        out.analysis_latency_ms = 0.5 * hop_ms + 500.0 * samples_used as f32 / self.range.sample_rate;
        out
    }
}
