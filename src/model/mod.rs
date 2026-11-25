//! App state that is not GUI drawing: settings, the CV Outputs rules, calibration, tuner,
//! note names and tap tempo. All of it is plain logic and covered by tests/.

pub mod calibration;
pub mod cv_outputs;
pub mod metronome;
pub mod notes;
pub mod settings;
pub mod tuner;
