//! Physical CV rendering for DC-coupled outputs (the UCX II's analog outs 3..6): each hop's
//! CvFrame becomes audio-rate samples. Pitch is held per block (never quantised, plus tune_st);
//! the trigger row carries a pulse per pick (DFAM) or the sustained gate with a retrig_ms low
//! gap per re-pick (Analog Synth); velocity is held. Each row has its own calibration and a
//! fixed-voltage test. Allocation-free.

use super::cv::CvFrame;
use crate::config::{
    CV_FIRST_JACK, CV_JACK_COUNT, CV_SIGNALS, CvMode, CvOutputConfig, CvSignal, EngineConfig,
};

const RETRIGGER_GAP_MS: f32 = 1.0; // low time forced between two pulses so both register

/// @param volts  wanted output voltage
/// @param out    the row's calibration
/// @return the sample value that produces it, clamped to -1..1
pub fn cv_sample(volts: f32, out: &CvOutputConfig) -> f32 {
    ((volts - out.offset_volts) / out.full_scale_volts).clamp(-1.0, 1.0)
}

fn samples_for(ms: f32, sample_rate: f64) -> u32 {
    (ms as f64 * 0.001 * sample_rate).round() as u32
}

#[derive(Default)]
pub struct CvRenderer {
    pulse_left: u32,
    gap_left: u32,
    last_volts: [f32; CV_JACK_COUNT],
}

impl CvRenderer {
    /// Volts sent to each jack (3..6) at the end of the last render, before calibration.
    pub fn last_volts(&self) -> [f32; CV_JACK_COUNT] {
        self.last_volts
    }

    fn signal_volts(cfg: &EngineConfig, signal: CvSignal, frame: &CvFrame, trigger_high: bool) -> f32 {
        match signal {
            CvSignal::Pitch => frame.pitch_volts + cfg.tune_semitones / 12.0,
            CvSignal::Trigger => {
                if trigger_high {
                    cfg.gate_volts
                } else {
                    0.0
                }
            }
            CvSignal::Velocity => frame.velocity_volts,
        }
    }

    /// Renders interleaved samples, CV_JACK_COUNT channels (jacks 3..6 in order); unassigned
    /// jacks are 0.
    /// @param cfg    live configuration (rate, mode, rows)
    /// @param frame  the CV to hold over this block
    /// @param out    destination, a multiple of CV_JACK_COUNT samples
    pub fn render(&mut self, cfg: &EngineConfig, frame: &CvFrame, out: &mut [f32]) {
        let sustained_gate = cfg.cv_mode == CvMode::Synth;
        if sustained_gate {
            // The jack follows the articulated gate; a re-pick drops it for retrig_ms so a
            // gate-only ADSR sees a fresh rising edge. The new pitch is already on its jack.
            self.pulse_left = 0;
            if frame.retrigger {
                self.gap_left = samples_for(cfg.retrigger_ms, cfg.sample_rate);
            }
        } else if frame.trigger {
            // A pick during a pulse gets a short low gap first, so the module sees two edges.
            self.gap_left =
                if self.pulse_left > 0 { samples_for(RETRIGGER_GAP_MS, cfg.sample_rate) } else { 0 };
            self.pulse_left = samples_for(cfg.trigger_ms, cfg.sample_rate);
        }
        out.fill(0.0);
        self.last_volts = [0.0; CV_JACK_COUNT];
        for sample_frame in out.as_chunks_mut::<CV_JACK_COUNT>().0 {
            let mut trigger_high = false;
            if self.gap_left > 0 {
                self.gap_left -= 1;
            } else if sustained_gate {
                trigger_high = frame.gate_volts > 0.0;
            } else if self.pulse_left > 0 {
                self.pulse_left -= 1;
                trigger_high = true;
            }
            for signal in CV_SIGNALS {
                let row = cfg.cv(signal);
                let Some(channel) = row.jack.checked_sub(CV_FIRST_JACK).filter(|c| *c < CV_JACK_COUNT) else {
                    continue;
                };
                let volts =
                    row.test_volts.unwrap_or_else(|| Self::signal_volts(cfg, signal, frame, trigger_high));
                sample_frame[channel] = cv_sample(volts, row);
                self.last_volts[channel] = volts;
            }
        }
    }
}
