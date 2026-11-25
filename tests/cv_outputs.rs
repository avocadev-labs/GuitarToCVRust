//! CV Outputs rules: everything starts off, jacks 1/2 are refused, presets per mode,
//! calibration math (port of tests/test_cv_outputs.py's intent).

use guitar_to_cv::config::{CvMode, CvSignal, DFAM_JACKS, SYNTH_JACKS};
use guitar_to_cv::model::calibration::{Calibration, from_one_reading, from_two_readings};
use guitar_to_cv::model::cv_outputs::{CvRuntime, CvSettings};
use guitar_to_cv::model::settings::Settings;

#[test]
fn every_output_starts_off() {
    let settings = Settings::default();
    let cfg = settings.engine_config(&CvRuntime::default());
    assert!(cfg.cv_out.iter().all(|row| row.jack == 0 && row.test_volts.is_none()));
}

#[test]
fn saved_settings_never_bring_an_output_back_on() {
    let settings = Settings::from_json(&Settings::default().to_json());
    assert!(settings.engine_config(&CvRuntime::default()).cv_out.iter().all(|r| r.jack == 0));
}

#[test]
fn mode_presets_match_the_pi_build() {
    let mut cv = CvSettings::default();
    assert_eq!(cv.jacks(), DFAM_JACKS);
    assert_eq!(DFAM_JACKS, [3, 5, 4]); // pitch 3 / trig 5 / vel 4
    cv.set_mode(&CvRuntime::default(), CvMode::Synth).expect("switch");
    assert_eq!(cv.jacks(), SYNTH_JACKS);
    assert_eq!(SYNTH_JACKS, [3, 6, 4]); // pitch 3 / gate 6 / vel 4
}

#[test]
fn monitor_jacks_and_shared_jacks_are_refused() {
    let mut cv = CvSettings::default();
    let mut runtime = CvRuntime::default();
    assert!(cv.set_jack(&runtime, CvSignal::Pitch, 1).is_err());
    assert!(cv.set_jack(&runtime, CvSignal::Pitch, 2).is_err());
    assert!(cv.set_jack(&runtime, CvSignal::Pitch, 7).is_err());
    runtime.set_enabled(&cv, CvSignal::Pitch, true).expect("pitch on");
    runtime.set_enabled(&cv, CvSignal::Velocity, true).expect("vel on");
    assert!(cv.set_jack(&runtime, CvSignal::Velocity, 3).is_err());
    cv.set_jack(&runtime, CvSignal::Trigger, 3).expect("a disabled row may share");
    assert!(runtime.set_enabled(&cv, CvSignal::Trigger, true).is_err());
}

#[test]
fn enabled_rows_reach_the_engine_and_tests_need_an_enabled_row() {
    let settings = Settings::default();
    let mut runtime = CvRuntime::default();
    assert!(runtime.set_test(CvSignal::Pitch, Some(1.0)).is_err());
    runtime.set_enabled(&settings.cv, CvSignal::Pitch, true).expect("on");
    runtime.set_test(CvSignal::Pitch, Some(3.0)).expect("3 V test");
    assert!(runtime.set_test(CvSignal::Pitch, Some(2.0)).is_err());
    let cfg = settings.engine_config(&runtime);
    assert_eq!(cfg.cv(CvSignal::Pitch).jack, 3);
    assert_eq!(cfg.cv(CvSignal::Pitch).test_volts, Some(3.0));
    runtime.set_enabled(&settings.cv, CvSignal::Pitch, false).expect("off");
    assert_eq!(runtime.tests[0], None);
}

#[test]
fn mode_switch_refuses_a_collision_between_enabled_rows() {
    let mut cv = CvSettings::default();
    let mut runtime = CvRuntime::default();
    cv.synth_jacks = [3, 4, 4];
    runtime.set_enabled(&cv, CvSignal::Trigger, true).expect("trig");
    runtime.set_enabled(&cv, CvSignal::Velocity, true).expect("vel");
    assert!(cv.set_mode(&runtime, CvMode::Synth).is_err());
    assert_eq!(cv.mode, CvMode::Dfam);
}

#[test]
fn one_point_calibration_makes_the_next_test_exact() {
    let nominal = Calibration { scale: 9.76, offset: 0.0 };
    // A TS cable that halves the balanced level: 1.000 V asked, 0.502 V measured.
    let cal = from_one_reading(nominal, 1.0, 0.502).expect("plausible");
    assert!((cal.scale - 4.899_52).abs() < 1e-3);
    let sample = (1.0 - cal.offset) / cal.scale;
    assert!((sample * cal.scale + cal.offset - 1.0).abs() < 1e-6);
    let real_line = |s: f32| s * 4.899_52;
    assert!((real_line(sample) - 1.0).abs() < 1e-3);
}

#[test]
fn two_point_calibration_fixes_scale_and_offset() {
    let nominal = Calibration { scale: 9.76, offset: 0.0 };
    // The real output: volts = 9.5 * sample + 0.004
    let read = |volts: f32| 9.5 * ((volts - nominal.offset) / nominal.scale) + 0.004;
    let cal = from_two_readings(nominal, read(0.0), read(1.0)).expect("plausible");
    assert!((cal.scale - 9.5).abs() < 1e-4);
    assert!((cal.offset - 0.004).abs() < 1e-5);
}

#[test]
fn implausible_readings_are_refused() {
    let nominal = Calibration { scale: 9.76, offset: 0.0 };
    assert!(from_one_reading(nominal, 1.0, 0.0).is_err());
    assert!(from_one_reading(nominal, 1.0, 5.0).is_err());
    assert!(from_two_readings(nominal, 1.0, 0.0).is_err());
}
