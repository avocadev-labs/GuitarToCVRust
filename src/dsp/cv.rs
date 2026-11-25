//! Control-voltage frame: the tracker's output in volts, before the physical rendering.

use super::tracker::TrackerOutput;
use crate::config::EngineConfig;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CvFrame {
    /// 1 V per octave above ref_hz, never quantised.
    pub pitch_volts: f32,
    /// 0 or gate_volts.
    pub gate_volts: f32,
    /// Continuous picking envelope.
    pub expression_volts: f32,
    /// Peak of the last pick attack, held.
    pub velocity_volts: f32,
    /// A pick attack happened on this hop.
    pub trigger: bool,
    /// Analog Synth: drop the gate for retrig_ms, then raise it again.
    pub retrigger: bool,
}

/// Maps the tracker state to volts.
/// @param out  tracker state for this hop
/// @param cfg  scaling (ref_hz, expression range, gate level)
pub fn to_cv(out: &TrackerOutput, cfg: &EngineConfig) -> CvFrame {
    let span = -cfg.expr_floor_db;
    let level = ((out.expr_db - cfg.expr_floor_db) / span).clamp(0.0, 1.0);
    CvFrame {
        pitch_volts: if out.hz > 0.0 { (out.hz / cfg.ref_hz).log2() } else { 0.0 },
        gate_volts: if out.gate { cfg.gate_volts } else { 0.0 },
        expression_volts: level * cfg.expr_full_scale_volts,
        velocity_volts: out.velocity * cfg.expr_full_scale_volts,
        trigger: out.onset,
        retrigger: false,
    }
}
