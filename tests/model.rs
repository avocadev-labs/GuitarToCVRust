//! Tuner, note names, tap tempo, device choice and the per-hop processor.

mod common;

use common::*;
use guitar_to_cv::audio::devices::{allowed, choose};
use guitar_to_cv::config::{CvMode, HOP, Instrument};
use guitar_to_cv::engine::processor::Processor;
use guitar_to_cv::model::cv_outputs::CvRuntime;
use guitar_to_cv::model::metronome::TapTempo;
use guitar_to_cv::model::notes::{nearest_note, note_name};
use guitar_to_cv::model::settings::Settings;
use guitar_to_cv::model::tuner::{TunerMode, nearest_string};

#[test]
fn note_names_and_cents_are_display_only() {
    assert_eq!(note_name(40), "E2");
    assert_eq!(note_name(23), "B0");
    let (midi, cents) = nearest_note(452.0).expect("pitch");
    assert_eq!(note_name(midi), "A4");
    assert!((cents - 46.58).abs() < 0.05);
    assert!(nearest_note(0.0).is_none());
}

#[test]
fn tuner_modes_pick_strings_and_ranges() {
    assert_eq!(TunerMode::Bass5.strings()[0], 23);
    assert_eq!(nearest_string(TunerMode::Guitar6, 108.0), Some(1));
    assert_eq!(nearest_string(TunerMode::Bass5, 31.5), Some(0));
    assert_eq!(TunerMode::Guitar6.instrument(), Instrument::Guitar);
    assert_eq!(TunerMode::Bass4.instrument(), Instrument::Bass);
    let settings = Settings { tuner_mode: TunerMode::Bass5, ..Settings::default() };
    assert_eq!(settings.engine_config(&CvRuntime::default()).min_hz, 28.0);
}

#[test]
fn tap_tempo_averages_and_resets_after_a_pause() {
    let mut taps = TapTempo::default();
    assert_eq!(taps.tap(10.0), None);
    assert_eq!(taps.tap(10.5), Some(120.0));
    assert_eq!(taps.tap(11.0), Some(120.0));
    assert_eq!(taps.tap(20.0), None);
    assert_eq!(taps.tap(20.25), Some(240.0));
}

#[test]
fn device_choice_prefers_the_ucx_and_never_the_aggregate() {
    assert!(!allowed("UCX2 Live"));
    assert!(allowed("Fireface UCX II (24265461)"));
    let names = vec!["MacBook Pro Microphone".to_string(), "Fireface UCX II (24265461)".to_string()];
    assert_eq!(choose(&names, None), Some(1));
    assert_eq!(choose(&names, Some("MacBook Pro Microphone")), Some(0));
    assert_eq!(choose(&names, Some("Gone")), Some(1));
    assert_eq!(choose(&names[..1], None), None); // no UCX: nothing is opened automatically
    assert_eq!(choose(&[], None), None);
}

#[test]
fn processor_switches_instrument_live_and_tracks_low_b() {
    let rate = 44100.0;
    let mut processor = Processor::new(rate);
    let signal = render_clean(rate, 1.5, &[pluck_weak(0.1, 1.4, steady(30.87), 0.5, 0.3)]);
    let guitar = Settings::default().engine_config(&CvRuntime::default());
    let mut bass_cfg = guitar;
    bass_cfg.apply_instrument(Instrument::Bass);
    bass_cfg.cv_mode = CvMode::Synth;
    let mut at_one_second = None;
    let mut max_micros = 0.0f32;
    for (i, block) in signal.samples.as_chunks::<HOP>().0.iter().enumerate() {
        // Guitar range first (cannot see low B), then the tuner switches to Bass 5.
        let cfg = if i < 20 { &guitar } else { &bass_cfg };
        let hop = processor.process(cfg, block);
        max_micros = max_micros.max(hop.process_micros);
        if i == (rate / HOP as f64) as usize {
            at_one_second = Some(hop);
        }
    }
    let hop = at_one_second.expect("one second of hops");
    assert!(hop.out.gate);
    assert!(cents_off(hop.out.hz as f64, 30.87).abs() < 5.0);
    assert!(hop.fundamental_hz > 0.0 && cents_off(hop.fundamental_hz as f64, 30.87).abs() < 5.0);
    assert!(hop.cv.gate_volts > 0.0);
    println!("  processor worst hop {max_micros:.0} us of {:.0} us", 1e6 * HOP as f64 / rate);
}
