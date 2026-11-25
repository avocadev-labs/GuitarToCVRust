//! Tracker cases ported from the Pi engine's tests/test_tracker.cpp (48 kHz, as there).

mod common;

use common::*;
use guitar_to_cv::config::{EngineConfig, set_param};
use guitar_to_cv::dsp::cv::to_cv;
use guitar_to_cv::dsp::tracker::TrackerOutput;

fn guitar() -> EngineConfig {
    EngineConfig::default()
}

#[test]
fn does_not_quantise_an_off_pitch_note() {
    // 452 Hz sits 47 cents above A4; a quantiser would report 440 or 466.
    let run = track(&render_clean(48000.0, 1.2, &[pluck(0.1, 1.0, steady(452.0))]), &guitar());
    let f = run.at(0.6);
    assert!(f.gate);
    assert!(cents_off(f.hz as f64, 452.0).abs() < 3.0, "{}", cents_off(f.hz as f64, 452.0));
}

#[test]
fn is_silent_on_silence_and_noise() {
    let run = track(&render(48000.0, 2.0, &[], -50.0), &guitar());
    assert!(run.frames.iter().all(|f| !f.gate));
    assert_eq!(run.onsets(), 0);
}

#[test]
fn opens_and_closes_the_gate_with_the_note() {
    let run = track(&render_clean(48000.0, 2.0, &[pluck(0.5, 0.8, steady(196.0))]), &guitar());
    assert!(!run.at(0.45).gate);
    assert!(run.at(0.56).gate);
    assert!(run.at(1.2).gate);
    assert!(!run.at(1.5).gate);
    assert_eq!(run.onsets(), 1);
}

#[test]
fn holds_the_last_pitch_after_the_gate_closes() {
    let run = track(&render_clean(48000.0, 2.0, &[pluck(0.2, 0.6, steady(146.83))]), &guitar());
    let f = run.at(1.8);
    assert!(!f.gate);
    assert!(cents_off(f.hz as f64, 146.83).abs() < 10.0);
}

fn cents_span(run: &Run, from: f64, to: f64, reference: f64) -> (f64, f64) {
    let mut lowest = f64::MAX;
    let mut highest = f64::MIN;
    for f in &run.frames[run.index(from)..run.index(to)] {
        assert!(f.gate);
        let c = cents_off(f.hz as f64, reference);
        lowest = lowest.min(c);
        highest = highest.max(c);
    }
    (lowest, highest)
}

#[test]
fn preserves_vibrato_depth() {
    let run = track(&render_clean(48000.0, 2.0, &[pluck(0.1, 1.8, vibrato(220.0, 6.0, 40.0))]), &guitar());
    let (lowest, highest) = cents_span(&run, 0.4, 1.6, 220.0);
    assert!((highest - 40.0).abs() < 5.0, "{highest}");
    assert!((lowest + 40.0).abs() < 5.0, "{lowest}");
}

#[test]
fn follows_a_bend_continuously() {
    let run = track(&render_clean(48000.0, 1.6, &[pluck(0.1, 1.4, bend(196.0, 200.0, 0.3, 0.6))]), &guitar());
    assert!(cents_off(run.at(0.3).hz as f64, 196.0).abs() < 5.0);
    assert!((cents_off(run.at(1.2).hz as f64, 196.0) - 200.0).abs() < 5.0);
    // No step larger than a few cents between hops: the glide is not staircased.
    for i in run.index(0.35)..run.index(1.0) {
        let step = cents_off(run.frames[i + 1].hz as f64, run.frames[i].hz as f64);
        assert!(step.abs() < 8.0, "step {step} at hop {i}");
    }
}

#[test]
fn retriggers_on_each_pick_attack() {
    let plucks =
        [pluck(0.1, 0.5, steady(110.0)), pluck(0.6, 0.5, steady(164.81)), pluck(1.1, 0.4, steady(110.0))];
    let run = track(&render_clean(48000.0, 1.6, &plucks), &guitar());
    assert_eq!(run.onsets(), 3);
    assert!(cents_off(run.at(0.9).hz as f64, 164.81).abs() < 5.0);
}

#[test]
fn never_reports_an_octave_error_on_low_strings() {
    for hz in [82.41, 98.0, 110.0, 146.83] {
        let run =
            track(&render_clean(48000.0, 1.4, &[pluck_weak(0.1, 1.2, steady(hz), 0.5, 0.15)]), &guitar());
        for f in &run.frames[run.index(0.2)..run.index(1.0)] {
            if f.gate {
                assert!(cents_off(f.hz as f64, hz).abs() < 50.0, "{hz} Hz read {}", f.hz);
            }
        }
        assert!(run.at(0.5).gate);
    }
}

#[test]
fn bass_preset_tracks_a_five_string_without_octave_errors() {
    for hz in [30.87, 41.2, 55.0, 196.0] {
        let run = track(&render_clean(48000.0, 1.6, &[pluck_weak(0.1, 1.4, steady(hz), 0.5, 0.3)]), &bass());
        assert!(run.at(0.6).gate, "{hz}");
        assert!(cents_off(run.at(0.6).hz as f64, hz).abs() < 5.0, "{hz}");
        for f in &run.frames[run.index(0.25)..run.index(1.2)] {
            if f.gate {
                assert!(cents_off(f.hz as f64, hz).abs() < 50.0);
            }
        }
    }
}

/// Mean cents error over the sustained part of one plucked open string.
fn settled_cents_error(hz: f64, cfg: &EngineConfig, rate: f64) -> f64 {
    let run = track(&render_clean(rate, 2.0, &[pluck_weak(0.1, 1.8, steady(hz), 0.5, 0.3)]), cfg);
    let errors: Vec<f64> = run.frames[run.index(0.6)..run.index(1.6)]
        .iter()
        .filter(|f| f.gate)
        .map(|f| cents_off(f.hz as f64, hz))
        .collect();
    if errors.is_empty() { 1e9 } else { errors.iter().sum::<f64>() / errors.len() as f64 }
}

#[test]
fn tuner_accuracy_open_strings_within_one_cent() {
    for rate in [48000.0, 44100.0] {
        for hz in [82.41, 110.0, 146.83, 196.0, 246.94, 329.63] {
            let error = settled_cents_error(hz, &guitar(), rate);
            println!("  {rate} Hz  guitar {hz:7.2} Hz: {error:+.3} cents");
            assert!(error.abs() < 1.0);
        }
        for hz in [30.87, 41.2, 55.0, 73.42, 98.0] {
            let error = settled_cents_error(hz, &bass(), rate);
            println!("  {rate} Hz  bass   {hz:7.2} Hz: {error:+.3} cents");
            assert!(error.abs() < 1.0);
        }
    }
}

#[test]
fn gate_threshold_is_adjustable() {
    let quiet = render_clean(48000.0, 1.0, &[pluck_at(0.1, 0.8, steady(220.0), 0.004)]);
    let strict = EngineConfig { gate_on_db: -30.0, ..guitar() };
    let sensitive = EngineConfig { gate_on_db: -60.0, expr_floor_db: -70.0, ..guitar() };
    assert!(!track(&quiet, &strict).at(0.3).gate);
    assert!(track(&quiet, &sensitive).at(0.3).gate);
}

#[test]
fn smoothing_slows_the_pitch() {
    let signal = render_clean(48000.0, 2.0, &[pluck(0.1, 1.8, vibrato(220.0, 6.0, 40.0))]);
    let run = track(&signal, &EngineConfig { smoothing_ms: 200.0, ..guitar() });
    let highest = run.frames[run.index(0.6)..run.index(1.6)]
        .iter()
        .map(|f| cents_off(f.hz as f64, 220.0))
        .fold(f64::MIN, f64::max);
    assert!(highest < 15.0);
}

#[test]
fn velocity_follows_picking_strength() {
    let soft = track(&render_clean(48000.0, 0.8, &[pluck_at(0.1, 0.6, steady(196.0), 0.05)]), &guitar());
    let hard = track(&render_clean(48000.0, 0.8, &[pluck_at(0.1, 0.6, steady(196.0), 0.6)]), &guitar());
    assert!(hard.at(0.3).velocity > soft.at(0.3).velocity + 0.2);
}

#[test]
fn cv_pitch_is_one_volt_per_octave() {
    let cfg = EngineConfig::default();
    let mut out = TrackerOutput { hz: 220.0, gate: true, expr_db: 0.0, ..Default::default() };
    let cv = to_cv(&out, &cfg);
    assert!((cv.pitch_volts - 2.0).abs() < 1e-4);
    assert!((cv.gate_volts - 5.0).abs() < 1e-6);
    assert!((cv.expression_volts - 5.0).abs() < 1e-4);
    out.hz = 452.0;
    assert!((to_cv(&out, &cfg).pitch_volts - (452.0f32 / 55.0).log2()).abs() < 1e-4);
}

#[test]
fn set_param_validates_keys_and_ranges() {
    let mut cfg = EngineConfig::default();
    assert!(set_param(&mut cfg, "smoothing_ms", 12.0));
    assert_eq!(cfg.smoothing_ms, 12.0);
    assert!(!set_param(&mut cfg, "smoothing_ms", -1.0));
    assert!(!set_param(&mut cfg, "no_such_param", 1.0));
    assert!(set_param(&mut cfg, "retrig_ms", 5.0));
    assert!(!set_param(&mut cfg, "retrig_ms", 0.1));
    assert!(set_param(&mut cfg, "tune_st", -0.25));
    assert!(set_param(&mut cfg, "mute_drop_db", 0.0));
}
