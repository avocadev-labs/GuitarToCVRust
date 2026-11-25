//! The per-hop chain of the live engine: tracker -> tuner meter -> volts -> articulation.
//! Runs on the audio input thread; allocation-free after construction.

use std::time::Instant;

use crate::config::{CvMode, EngineConfig, FUNDAMENTAL_EVERY_HOPS, Instrument};
use crate::dsp::articulation::Articulator;
use crate::dsp::cv::{CvFrame, to_cv};
use crate::dsp::fundamental::FundamentalMeter;
use crate::dsp::tracker::{Tracker, TrackerOutput};

/// Everything one hop produced.
#[derive(Clone, Copy, Debug, Default)]
pub struct HopResult {
    pub out: TrackerOutput,
    pub cv: CvFrame,
    /// Tuner reading of the first partial, 0 when none.
    pub fundamental_hz: f32,
    /// Time this hop took to process.
    pub process_micros: f32,
}

pub struct Processor {
    guitar: Tracker,
    bass: Tracker,
    active: Instrument,
    articulator: Articulator,
    fundamental: FundamentalMeter,
    fundamental_hz: f32,
    hops: u64,
}

impl Processor {
    /// Builds both instrument trackers up front, so switching instrument never allocates.
    /// @param sample_rate  input rate in Hz
    pub fn new(sample_rate: f64) -> Self {
        let mut guitar_cfg = EngineConfig { sample_rate, ..EngineConfig::default() };
        guitar_cfg.apply_instrument(Instrument::Guitar);
        let mut bass_cfg = guitar_cfg;
        bass_cfg.apply_instrument(Instrument::Bass);
        Self {
            guitar: Tracker::new(&guitar_cfg),
            bass: Tracker::new(&bass_cfg),
            active: Instrument::Guitar,
            articulator: Articulator::default(),
            fundamental: FundamentalMeter::new(sample_rate),
            fundamental_hz: 0.0,
            hops: 0,
        }
    }

    fn tracker(&mut self) -> &mut Tracker {
        match self.active {
            Instrument::Guitar => &mut self.guitar,
            Instrument::Bass => &mut self.bass,
        }
    }

    /// Processes one hop of mono input.
    /// @param live   the live configuration; its `instrument` picks the tracker
    /// @param block  config::HOP samples in -1..1
    pub fn process(&mut self, live: &EngineConfig, block: &[f32]) -> HopResult {
        let started = Instant::now();
        if live.instrument != self.active {
            self.active = live.instrument;
            self.tracker().reset();
            self.articulator.reset();
            self.fundamental.restart();
        }
        let tracker = self.tracker();
        tracker.set_live(live);
        let out = tracker.process(block);
        let cfg = *tracker.config();
        let hop_ms = 1000.0 * block.len() as f32 / cfg.sample_rate as f32;

        if out.onset {
            self.fundamental.restart();
        }
        self.fundamental.push(block);
        if !out.gate {
            self.fundamental_hz = 0.0;
        } else if self.hops.is_multiple_of(FUNDAMENTAL_EVERY_HOPS) {
            self.fundamental_hz = self.fundamental.measure(out.hz);
        }

        let mut cv = to_cv(&out, &cfg);
        match cfg.cv_mode {
            CvMode::Synth => self.articulator.process(&cfg, &out, &mut cv, hop_ms),
            CvMode::Dfam => self.articulator.reset(),
        }
        self.hops += 1;
        HopResult {
            out,
            cv,
            fundamental_hz: self.fundamental_hz,
            process_micros: started.elapsed().as_secs_f32() * 1e6,
        }
    }
}
