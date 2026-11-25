//! Every tunable default and constant of the app, plus the live-parameter table.
//!
//! Ported from the Pi engine's `engine/config.*`. Fields of [`EngineConfig`] marked "live" may
//! change while audio runs (the GUI sends a fresh copy through a lock-free buffer).

/// First analog line output that may carry CV. Outputs 1/2 feed the monitors and never do.
pub const CV_FIRST_JACK: usize = 3;
/// CV jacks: analog line outputs 3..=6 (all DC-coupled on the UCX II).
pub const CV_JACK_COUNT: usize = 4;
/// At the +19 dBu reference level a full-scale sample is nominally 9.76 V. Uncalibrated: the
/// per-row calibration replaces it.
pub const CV_NOMINAL_FULL_SCALE_VOLTS: f32 = 9.76;
/// A pitch step this large with no pick attack is treated as a detector error until it persists.
pub const OCTAVE_JUMP_SEMITONES: f32 = 11.0;
/// Input frames per analysis step (2.9 ms at 44.1 kHz).
pub const HOP: usize = 128;
/// Sample rate the app expects from the interface; another rate works but is flagged in the UI.
pub const PREFERRED_SAMPLE_RATE: u32 = 44_100;
/// Name fragment of the UCX II's own CoreAudio device.
pub const PREFERRED_DEVICE: &str = "Fireface";
/// Aggregate device that must never be used (it is refused in the device list).
pub const FORBIDDEN_DEVICE: &str = "UCX2 Live";
/// Zero-based input channel of Inst/Line 3 (Hi-Z).
pub const DEFAULT_INPUT_CHANNEL: usize = 2;
/// Test voltages: 0/1 V calibrate a jack, 1/3 V trim a VCO's volt-per-octave scale.
pub const TEST_VOLTS: [f32; 3] = [0.0, 1.0, 3.0];
/// The calibration flow sends this voltage and asks for the multimeter reading.
pub const CALIBRATION_TEST_VOLTS: f32 = 1.0;
/// Plausible calibration results; anything outside is refused as a probing mistake.
pub const FULL_SCALE_RANGE_VOLTS: (f32, f32) = (1.0, 20.0);
pub const OFFSET_RANGE_VOLTS: (f32, f32) = (-1.0, 1.0);
/// The tuner shows the needle within this many cents and calls a string tuned within IN_TUNE.
pub const TUNER_METER_CENTS: f32 = 50.0;
pub const TUNER_IN_TUNE_CENTS: f32 = 2.0;
/// Seconds of pitch history drawn on the Play tab.
pub const PLAY_TRAIL_SECONDS: f64 = 4.0;
/// The tuner reading is refreshed every this many hops (about 34 times a second at 44.1 kHz).
pub const FUNDAMENTAL_EVERY_HOPS: u64 = 10;
/// Largest output callback the CV renderer handles in one go; bigger buffers are chunked.
pub const MAX_RENDER_FRAMES: usize = 1024;
/// Metronome limits and click shape.
pub const BPM_RANGE: (f32, f32) = (30.0, 300.0);
pub const CLICK_ACCENT_HZ: f32 = 1760.0;
pub const CLICK_BEAT_HZ: f32 = 1175.0;
pub const CLICK_SECONDS: f32 = 0.06;
pub const TAP_RESET_SECONDS: f64 = 2.0;

/// What a CV row carries. Index into [`EngineConfig::cv_out`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CvSignal {
    Pitch = 0,
    Trigger = 1,
    Velocity = 2,
}

pub const CV_SIGNAL_COUNT: usize = 3;
pub const CV_SIGNALS: [CvSignal; CV_SIGNAL_COUNT] = [CvSignal::Pitch, CvSignal::Trigger, CvSignal::Velocity];

/// What the trigger row carries: a pulse per pick (DFAM) or a sustained ADSR gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum CvMode {
    #[default]
    Dfam,
    Synth,
}

/// Jack presets per mode, indexed by [`CvSignal`]: pitch / trigger-or-gate / velocity.
/// DFAM 3/5/4 is the user's patch; Analog Synth keeps pitch and velocity on 3/4 (a mult feeds
/// both instruments) and puts the gate on the free jack 6.
pub const DFAM_JACKS: [usize; CV_SIGNAL_COUNT] = [3, 5, 4];
pub const SYNTH_JACKS: [usize; CV_SIGNAL_COUNT] = [3, 6, 4];

/// One physical CV row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CvOutputConfig {
    /// Analog output 3..=6, 0 = off.
    pub jack: usize,
    /// Measured volts per unit of sample value.
    pub full_scale_volts: f32,
    /// Measured volts at sample value 0.
    pub offset_volts: f32,
    /// Some(v): hold this voltage (multimeter test).
    pub test_volts: Option<f32>,
}

impl Default for CvOutputConfig {
    fn default() -> Self {
        Self { jack: 0, full_scale_volts: CV_NOMINAL_FULL_SCALE_VOLTS, offset_volts: 0.0, test_volts: None }
    }
}

/// Instrument preset: guitar (drop D to the 24th fret) or a 5-string bass from low B.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Instrument {
    #[default]
    Guitar,
    Bass,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineConfig {
    // --- structural: fixed once a tracker is built ---
    pub sample_rate: f64,
    pub hop: usize,
    pub decimation: usize,
    pub instrument: Instrument,
    pub min_hz: f32,
    pub max_hz: f32,

    // --- live: pitch ---
    pub clarity_threshold: f32,
    pub confirm_hops: f32,
    pub smoothing_ms: f32,
    pub snap_semitones: f32,
    pub octave_confirm_ms: f32,
    pub dropout_hold_ms: f32,

    // --- live: gate and dynamics ---
    pub gate_on_db: f32,
    pub gate_hysteresis_db: f32,
    pub gate_release_ms: f32,
    pub onset_rise_db: f32,
    pub expr_smoothing_ms: f32,
    pub expr_floor_db: f32,

    // --- live: CV scaling ---
    /// Frequency that maps to 0 V (A1); 1 V per octave above. Never quantised.
    pub ref_hz: f32,
    pub expr_full_scale_volts: f32,
    pub gate_volts: f32,

    // --- live: physical CV outputs ---
    pub cv_out: [CvOutputConfig; CV_SIGNAL_COUNT],
    pub trigger_ms: f32,
    pub cv_mode: CvMode,
    pub tune_semitones: f32,

    // --- live: Analog Synth articulation ---
    pub retrigger_ms: f32,
    pub retrigger_wait_ms: f32,
    pub mute_drop_db: f32,
    pub tail_jump_ms: f32,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            hop: HOP,
            decimation: 2,
            instrument: Instrument::Guitar,
            min_hz: 70.0,
            max_hz: 1400.0,
            clarity_threshold: 0.80,
            confirm_hops: 2.0,
            smoothing_ms: 4.0,
            snap_semitones: 0.8,
            octave_confirm_ms: 20.0,
            dropout_hold_ms: 60.0,
            gate_on_db: -40.0,
            gate_hysteresis_db: 6.0,
            gate_release_ms: 30.0,
            onset_rise_db: 6.0,
            expr_smoothing_ms: 10.0,
            expr_floor_db: -50.0,
            ref_hz: 55.0,
            expr_full_scale_volts: 5.0,
            gate_volts: 5.0,
            cv_out: [CvOutputConfig::default(); CV_SIGNAL_COUNT],
            trigger_ms: 5.0,
            cv_mode: CvMode::Dfam,
            tune_semitones: 0.0,
            retrigger_ms: 2.0,
            retrigger_wait_ms: 25.0,
            mute_drop_db: 12.0,
            tail_jump_ms: 150.0,
        }
    }
}

impl EngineConfig {
    /// Applies an instrument preset: pitch range and analysis decimation.
    /// @param instrument  guitar (70..1400 Hz, decimation 2) or bass (28..600 Hz, decimation 4)
    pub fn apply_instrument(&mut self, instrument: Instrument) {
        let defaults = EngineConfig::default();
        let (min_hz, max_hz, decimation) = match instrument {
            Instrument::Guitar => (defaults.min_hz, defaults.max_hz, defaults.decimation),
            // Below low B (30.87 Hz) to above the 24th fret of a high C string (523 Hz).
            Instrument::Bass => (28.0, 600.0, 4),
        };
        self.min_hz = min_hz;
        self.max_hz = max_hz;
        self.decimation = decimation;
        self.instrument = instrument;
    }

    /// Copies every live field from `live`, keeping this config's structural fields.
    pub fn take_live(&mut self, live: &EngineConfig) {
        let structural = *self;
        *self = *live;
        self.sample_rate = structural.sample_rate;
        self.hop = structural.hop;
        self.decimation = structural.decimation;
        self.instrument = structural.instrument;
        self.min_hz = structural.min_hz;
        self.max_hz = structural.max_hz;
    }

    pub fn cv(&self, signal: CvSignal) -> &CvOutputConfig {
        &self.cv_out[signal as usize]
    }

    pub fn cv_mut(&mut self, signal: CvSignal) -> &mut CvOutputConfig {
        &mut self.cv_out[signal as usize]
    }
}

/// One live, range-checked parameter. A single table drives validation and the UI sliders.
pub struct ParamDef {
    pub key: &'static str,
    pub field: fn(&mut EngineConfig) -> &mut f32,
    pub min: f32,
    pub max: f32,
}

pub const PARAMS: &[ParamDef] = &[
    ParamDef { key: "clarity", field: |c| &mut c.clarity_threshold, min: 0.3, max: 0.99 },
    ParamDef { key: "confirm_hops", field: |c| &mut c.confirm_hops, min: 1.0, max: 16.0 },
    ParamDef { key: "smoothing_ms", field: |c| &mut c.smoothing_ms, min: 0.0, max: 500.0 },
    ParamDef { key: "snap_semitones", field: |c| &mut c.snap_semitones, min: 0.0, max: 24.0 },
    ParamDef { key: "octave_confirm_ms", field: |c| &mut c.octave_confirm_ms, min: 0.0, max: 200.0 },
    ParamDef { key: "dropout_hold_ms", field: |c| &mut c.dropout_hold_ms, min: 0.0, max: 1000.0 },
    ParamDef { key: "gate_on_db", field: |c| &mut c.gate_on_db, min: -90.0, max: 0.0 },
    ParamDef { key: "gate_hysteresis_db", field: |c| &mut c.gate_hysteresis_db, min: 0.0, max: 40.0 },
    ParamDef { key: "gate_release_ms", field: |c| &mut c.gate_release_ms, min: 0.0, max: 2000.0 },
    ParamDef { key: "onset_rise_db", field: |c| &mut c.onset_rise_db, min: 1.0, max: 40.0 },
    ParamDef { key: "expr_smoothing_ms", field: |c| &mut c.expr_smoothing_ms, min: 0.0, max: 1000.0 },
    ParamDef { key: "expr_floor_db", field: |c| &mut c.expr_floor_db, min: -90.0, max: -6.0 },
    ParamDef { key: "ref_hz", field: |c| &mut c.ref_hz, min: 8.0, max: 440.0 },
    ParamDef { key: "trig_ms", field: |c| &mut c.trigger_ms, min: 1.0, max: 20.0 },
    ParamDef { key: "tune_st", field: |c| &mut c.tune_semitones, min: -24.0, max: 24.0 },
    ParamDef { key: "retrig_ms", field: |c| &mut c.retrigger_ms, min: 0.5, max: 20.0 },
    ParamDef { key: "retrig_wait_ms", field: |c| &mut c.retrigger_wait_ms, min: 0.0, max: 100.0 },
    ParamDef { key: "mute_drop_db", field: |c| &mut c.mute_drop_db, min: 0.0, max: 40.0 },
    ParamDef { key: "tail_jump_ms", field: |c| &mut c.tail_jump_ms, min: 0.0, max: 1000.0 },
];

/// Looks up a live parameter by its snake_case key.
pub fn param(key: &str) -> Option<&'static ParamDef> {
    PARAMS.iter().find(|def| def.key == key)
}

/// Sets one live parameter by name.
/// @param cfg    configuration to modify
/// @param key    snake_case key, e.g. "smoothing_ms"
/// @param value  new value
/// @return false when the key is unknown or the value is out of range (cfg unchanged)
pub fn set_param(cfg: &mut EngineConfig, key: &str, value: f32) -> bool {
    match param(key) {
        Some(def) if value >= def.min && value <= def.max => {
            *(def.field)(cfg) = value;
            true
        }
        _ => false,
    }
}

/// A CV jack is 3..=6. Jacks 1/2 (the monitors) are never accepted.
pub fn is_cv_jack(jack: usize) -> bool {
    (CV_FIRST_JACK..CV_FIRST_JACK + CV_JACK_COUNT).contains(&jack)
}
