//! The CV Outputs model: which signal goes to which jack per mode, each row's calibration, and
//! the per-session enable/test state. Enabled rows and tests are never saved, so every output
//! starts OFF (a DC offset on the monitors is the risk).

use serde::{Deserialize, Serialize};

use super::calibration::Calibration;
use crate::config::{
    CV_NOMINAL_FULL_SCALE_VOLTS, CV_SIGNAL_COUNT, CV_SIGNALS, CvMode, CvSignal, DFAM_JACKS, EngineConfig,
    SYNTH_JACKS, TEST_VOLTS, is_cv_jack,
};

/// Saved CV settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CvSettings {
    pub mode: CvMode,
    pub dfam_jacks: [usize; CV_SIGNAL_COUNT],
    pub synth_jacks: [usize; CV_SIGNAL_COUNT],
    /// Per row (pitch / trigger / velocity); calibration stays with the row, not the jack.
    pub calibration: [Calibration; CV_SIGNAL_COUNT],
    pub tune_st: f32,
    pub trig_ms: f32,
    pub retrig_ms: f32,
    pub retrig_wait_ms: f32,
    pub mute_drop_db: f32,
}

impl Default for CvSettings {
    fn default() -> Self {
        let engine = EngineConfig::default();
        Self {
            mode: CvMode::Dfam,
            dfam_jacks: DFAM_JACKS,
            synth_jacks: SYNTH_JACKS,
            calibration: [Calibration { scale: CV_NOMINAL_FULL_SCALE_VOLTS, offset: 0.0 }; CV_SIGNAL_COUNT],
            tune_st: engine.tune_semitones,
            trig_ms: engine.trigger_ms,
            retrig_ms: engine.retrigger_ms,
            retrig_wait_ms: engine.retrigger_wait_ms,
            mute_drop_db: engine.mute_drop_db,
        }
    }
}

/// This session only: which rows are on and which hold a test voltage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CvRuntime {
    pub enabled: [bool; CV_SIGNAL_COUNT],
    pub tests: [Option<f32>; CV_SIGNAL_COUNT],
}

pub fn signal_name(mode: CvMode, signal: CvSignal) -> &'static str {
    match (signal, mode) {
        (CvSignal::Pitch, _) => "Pitch",
        (CvSignal::Trigger, CvMode::Dfam) => "Pick Trigger",
        (CvSignal::Trigger, CvMode::Synth) => "Gate",
        (CvSignal::Velocity, CvMode::Dfam) => "Pick Velocity",
        (CvSignal::Velocity, CvMode::Synth) => "Velocity",
    }
}

pub fn mode_name(mode: CvMode) -> &'static str {
    match mode {
        CvMode::Dfam => "DFAM",
        CvMode::Synth => "Analog Synth",
    }
}

impl CvSettings {
    /// The current mode's jack per row.
    pub fn jacks(&self) -> [usize; CV_SIGNAL_COUNT] {
        self.jacks_for(self.mode)
    }

    fn jacks_for(&self, mode: CvMode) -> [usize; CV_SIGNAL_COUNT] {
        match mode {
            CvMode::Dfam => self.dfam_jacks,
            CvMode::Synth => self.synth_jacks,
        }
    }

    /// Moves a row to another jack in the current mode's preset.
    /// @return Err for a non-CV jack (1/2 included) or one an enabled row already uses
    pub fn set_jack(&mut self, runtime: &CvRuntime, signal: CvSignal, jack: usize) -> Result<(), String> {
        if !is_cv_jack(jack) {
            return Err(format!("jack {jack} is not a CV jack (3..6)"));
        }
        let jacks = self.jacks();
        let taken = CV_SIGNALS.iter().any(|&other| {
            other != signal && runtime.enabled[other as usize] && jacks[other as usize] == jack
        });
        if taken && runtime.enabled[signal as usize] {
            return Err(format!("jack {jack} is already in use"));
        }
        match self.mode {
            CvMode::Dfam => self.dfam_jacks[signal as usize] = jack,
            CvMode::Synth => self.synth_jacks[signal as usize] = jack,
        }
        Ok(())
    }

    /// Switches mode; enabled rows move to the new mode's preset jacks.
    /// @return Err when the preset would put two enabled rows on one jack
    pub fn set_mode(&mut self, runtime: &CvRuntime, mode: CvMode) -> Result<(), String> {
        let target = self.jacks_for(mode);
        let mut used = Vec::new();
        for signal in CV_SIGNALS.into_iter().filter(|s| runtime.enabled[*s as usize]) {
            let jack = target[signal as usize];
            if used.contains(&jack) {
                return Err(format!("the {} preset puts two outputs on jack {jack}", mode_name(mode)));
            }
            used.push(jack);
        }
        self.mode = mode;
        Ok(())
    }
}

impl CvRuntime {
    /// Switches a row on or off. Switching off also ends its test.
    /// @return Err when another enabled row already uses this row's jack
    pub fn set_enabled(&mut self, settings: &CvSettings, signal: CvSignal, on: bool) -> Result<(), String> {
        let jacks = settings.jacks();
        let jack = jacks[signal as usize];
        if on
            && CV_SIGNALS
                .iter()
                .any(|&o| o != signal && self.enabled[o as usize] && jacks[o as usize] == jack)
        {
            return Err(format!("jack {jack} is already in use"));
        }
        self.enabled[signal as usize] = on;
        if !on {
            self.tests[signal as usize] = None;
        }
        Ok(())
    }

    /// Holds a fixed test voltage (0, 1 or 3 V) on an enabled row, or ends the test.
    pub fn set_test(&mut self, signal: CvSignal, volts: Option<f32>) -> Result<(), String> {
        if volts.is_some_and(|v| !TEST_VOLTS.contains(&v)) {
            return Err("test must be 0, 1 or 3 V".into());
        }
        if volts.is_some() && !self.enabled[signal as usize] {
            return Err("enable the output before testing it".into());
        }
        self.tests[signal as usize] = volts;
        Ok(())
    }

    pub fn all_off(&self) -> bool {
        !self.enabled.iter().any(|on| *on)
    }
}

/// Writes the CV part of the engine configuration: disabled rows get jack 0 (off).
pub fn apply(settings: &CvSettings, runtime: &CvRuntime, cfg: &mut EngineConfig) {
    let jacks = settings.jacks();
    for signal in CV_SIGNALS {
        let i = signal as usize;
        let row = cfg.cv_mut(signal);
        row.jack = if runtime.enabled[i] { jacks[i] } else { 0 };
        row.full_scale_volts = settings.calibration[i].scale;
        row.offset_volts = settings.calibration[i].offset;
        row.test_volts = if runtime.enabled[i] { runtime.tests[i] } else { None };
    }
    cfg.cv_mode = settings.mode;
    cfg.tune_semitones = settings.tune_st;
    cfg.trigger_ms = settings.trig_ms;
    cfg.retrigger_ms = settings.retrig_ms;
    cfg.retrigger_wait_ms = settings.retrig_wait_ms;
    cfg.mute_drop_db = settings.mute_drop_db;
}
