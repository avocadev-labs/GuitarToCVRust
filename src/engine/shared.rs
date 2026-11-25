//! Plain-data snapshots exchanged between the GUI and the audio threads through lock-free
//! triple buffers (no locks, no allocation on the audio side).

use crate::config::{CV_JACK_COUNT, Instrument};
use crate::dsp::cv::CvFrame;

/// The engine's state after its latest hop, for the GUI.
#[derive(Clone, Copy, Debug, Default)]
pub struct Telemetry {
    pub hops: u64,
    pub sample_rate: f64,
    pub instrument: Instrument,
    pub hz: f32,
    pub raw_hz: f32,
    pub clarity: f32,
    pub gate: bool,
    /// Pick attacks since the stream started.
    pub onsets: u64,
    pub env_db: f32,
    /// Peak of the latest hop's raw input, dBFS.
    pub input_peak_db: f32,
    pub velocity: f32,
    pub fundamental_hz: f32,
    pub latency_ms: f32,
    pub cv_pitch_volts: f32,
    pub cv_gate_volts: f32,
    pub cv_velocity_volts: f32,
    pub retriggers: u64,
    pub process_micros: f32,
    pub process_micros_max: f32,
}

/// Latest CV for the output thread. Counters, not flags, so a pick is never lost when two
/// hops arrive between two output callbacks.
#[derive(Clone, Copy, Debug, Default)]
pub struct CvState {
    pub frame: CvFrame,
    pub trigger_seq: u64,
    pub retrigger_seq: u64,
}

/// What the output thread last sent, for the GUI.
#[derive(Clone, Copy, Debug, Default)]
pub struct OutputTelemetry {
    pub volts: [f32; CV_JACK_COUNT],
    pub channels: usize,
    pub sample_rate: u32,
    pub callbacks: u64,
}
