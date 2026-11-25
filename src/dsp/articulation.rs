//! "Analog Synth" articulation (cv_mode Synth): turns the tracker's per-hop output into what a
//! monophonic synth with an ADSR on its VCA needs.
//!
//! - Gate: opens on a confirmed note, follows the level (not the pitch lock) through the decay,
//!   closes below gate_on_db - gate_hysteresis_db for gate_release_ms, or on a sharp drop (mute).
//! - Retrigger: a pick while the gate is high keeps the old note until the new pitch confirms
//!   (at most retrig_wait_ms), then asks the renderer for a retrig_ms low gap. Slides, bends and
//!   hammer-ons never retrigger.
//! - Pitch: the last reliable pitch, held while the tracker is unsure; an octave-sized jump with
//!   no pick must persist for tail_jump_ms.
//! - Velocity: the attack peak, latched when the gate (re)opens, held until the next note.

use super::cv::CvFrame;
use super::tracker::TrackerOutput;
use crate::config::{EngineConfig, OCTAVE_JUMP_SEMITONES};

const VELOCITY_GROW_MS: f32 = 15.0; // the tracker's attack-peak window (10 ms) plus a hop
const RECENT_ONSET_MS: f32 = 60.0; // a note opening later than this had no pick of its own
// After a pick any confirmed pitch is the new note, octave or not; the tail guard starts later.
const PICK_SETTLE_MS: f32 = 120.0;
// The mute detector arms this long after an attack, so the pick transient's own fall is over.
const MUTE_ARM_MS: f32 = 80.0;
// A ringing string decays far slower than this; a muted one far faster.
const MUTE_FOLLOW_DB_PER_S: f32 = 40.0;

pub struct Articulator {
    open: bool,
    /// False after a close until a pick or a closed tracker gate.
    armed: bool,
    /// A re-pick waiting for its pitch.
    pending: bool,
    pending_ms: f32,
    since_onset_ms: f32,
    since_attack_ms: f32,
    below_ms: f32,
    /// Peak follower that decays like a ringing string at most.
    mute_ref_db: f32,
    jump_ms: f32,
    pitch_volts: f32,
    velocity_volts: f32,
}

impl Default for Articulator {
    fn default() -> Self {
        Self {
            open: false,
            armed: true,
            pending: false,
            pending_ms: 0.0,
            since_onset_ms: 1e9,
            since_attack_ms: 1e9,
            below_ms: 0.0,
            mute_ref_db: -120.0,
            jump_ms: 0.0,
            pitch_volts: 0.0,
            velocity_volts: 0.0,
        }
    }
}

impl Articulator {
    /// Forgets the current note (gate closed, pitch and velocity kept); call while the mode is off.
    pub fn reset(&mut self) {
        self.open = false;
        self.pending = false;
        self.armed = true;
    }

    /// Rewrites one hop's CV for an ADSR voice: pitch, gate, velocity and retrigger.
    /// @param cfg    live configuration
    /// @param input  the tracker's output for this hop
    /// @param frame  to_cv(input, cfg), modified in place
    /// @param hop_ms hop length in milliseconds
    pub fn process(&mut self, cfg: &EngineConfig, input: &TrackerOutput, frame: &mut CvFrame, hop_ms: f32) {
        self.since_onset_ms += hop_ms;
        self.since_attack_ms += hop_ms;
        if input.onset {
            self.since_onset_ms = 0.0;
        }
        if input.onset || !input.gate {
            self.armed = true;
        }

        let mut retrigger = false;
        if !self.open {
            if input.gate && self.armed {
                self.start_note(input, frame);
            }
        } else if self.released(cfg, input, hop_ms) {
            // Checked first: the hop that ends a note never moves its pitch.
            self.open = false;
            self.pending = false;
            self.armed = false; // a mute with the tracker still locked must not reopen at once
        } else {
            if input.onset {
                self.pending = true;
                self.pending_ms = 0.0;
            }
            if self.pending {
                // The tracker drops its lock on every pick, so its gate is high again only once
                // the new pitch is confirmed; until then the old note keeps sounding.
                self.pending_ms += hop_ms;
                if input.gate || self.pending_ms >= cfg.retrigger_wait_ms {
                    self.start_note(input, frame);
                    retrigger = true;
                }
            } else {
                self.follow_pitch(cfg, input, frame, hop_ms);
                if self.since_onset_ms <= VELOCITY_GROW_MS {
                    self.velocity_volts = self.velocity_volts.max(frame.velocity_volts);
                }
            }
        }
        frame.pitch_volts = self.pitch_volts;
        frame.gate_volts = if self.open { cfg.gate_volts } else { 0.0 };
        frame.velocity_volts = self.velocity_volts;
        frame.retrigger = retrigger;
    }

    fn start_note(&mut self, input: &TrackerOutput, frame: &CvFrame) {
        if input.gate {
            self.pitch_volts = frame.pitch_volts; // a re-pick that timed out keeps the old pitch
        }
        // A note with no pick of its own (a swell, a hammer-on from silence) gets its level.
        self.velocity_volts =
            if self.since_onset_ms < RECENT_ONSET_MS { frame.velocity_volts } else { frame.expression_volts };
        self.open = true;
        self.pending = false;
        self.since_attack_ms = 0.0;
        self.below_ms = 0.0;
        self.jump_ms = 0.0;
    }

    fn follow_pitch(&mut self, cfg: &EngineConfig, input: &TrackerOutput, frame: &CvFrame, hop_ms: f32) {
        if !input.gate {
            self.jump_ms = 0.0; // the tracker is unsure (a quiet tail): hold the last reliable pitch
            return;
        }
        let semitones = 12.0 * (frame.pitch_volts - self.pitch_volts).abs();
        let settling = self.since_onset_ms < PICK_SETTLE_MS;
        let accept = semitones < OCTAVE_JUMP_SEMITONES || settling || {
            self.jump_ms += hop_ms;
            self.jump_ms >= cfg.tail_jump_ms
        };
        if accept {
            self.pitch_volts = frame.pitch_volts; // bends and slides pass through unquantised
            self.jump_ms = 0.0;
        }
    }

    fn released(&mut self, cfg: &EngineConfig, input: &TrackerOutput, hop_ms: f32) -> bool {
        let close_db = cfg.gate_on_db - cfg.gate_hysteresis_db;
        self.below_ms = if input.env_db < close_db { self.below_ms + hop_ms } else { 0.0 };
        let faded = self.below_ms >= cfg.gate_release_ms && !input.gate;

        if self.since_attack_ms < MUTE_ARM_MS {
            self.mute_ref_db = input.env_db;
            return faded;
        }
        self.mute_ref_db = input.env_db.max(self.mute_ref_db - MUTE_FOLLOW_DB_PER_S * 0.001 * hop_ms);
        let muted = cfg.mute_drop_db > 0.0 && input.env_db < self.mute_ref_db - cfg.mute_drop_db;
        faded || muted
    }
}
