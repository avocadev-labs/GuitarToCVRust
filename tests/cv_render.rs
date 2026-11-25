//! Physical CV rendering, ported from tests/test_cv_output.cpp.

mod common;

use common::*;
use guitar_to_cv::config::{
    CV_FIRST_JACK, CV_JACK_COUNT, CV_NOMINAL_FULL_SCALE_VOLTS, CvOutputConfig, CvSignal, EngineConfig, HOP,
};
use guitar_to_cv::dsp::cv::{CvFrame, to_cv};
use guitar_to_cv::dsp::cv_render::{CvRenderer, cv_sample};
use guitar_to_cv::dsp::tracker::Tracker;

fn assigned() -> EngineConfig {
    let mut cfg = EngineConfig::default();
    cfg.cv_mut(CvSignal::Pitch).jack = 3;
    cfg.cv_mut(CvSignal::Velocity).jack = 4;
    cfg.cv_mut(CvSignal::Trigger).jack = 5;
    cfg
}

fn rising_edges(samples: &[f32]) -> usize {
    let mut previous = 0.0;
    samples
        .iter()
        .filter(|&&s| {
            let edge = s > 0.1 && previous <= 0.1;
            previous = s;
            edge
        })
        .count()
}

/// Tracks a signal hop by hop and renders one jack, as the live engine does.
fn track_and_render(signal: &TestSignal, cfg: &EngineConfig, jack: usize) -> Vec<f32> {
    let cfg = EngineConfig { sample_rate: signal.sample_rate, ..*cfg };
    let mut tracker = Tracker::new(&cfg);
    let mut renderer = CvRenderer::default();
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    let mut line = Vec::new();
    for block in signal.samples.as_chunks::<HOP>().0.iter() {
        let frame = to_cv(&tracker.process(block), &cfg);
        renderer.render(&cfg, &frame, &mut hop);
        line.extend(hop.as_chunks::<CV_JACK_COUNT>().0.iter().map(|f| f[jack - CV_FIRST_JACK]));
    }
    line
}

#[test]
fn outputs_start_off_and_render_silence() {
    let cfg = EngineConfig::default();
    let mut renderer = CvRenderer::default();
    let frame = CvFrame { pitch_volts: 2.0, velocity_volts: 3.0, trigger: true, ..Default::default() };
    let mut hop = vec![9.0f32; HOP * CV_JACK_COUNT];
    renderer.render(&cfg, &frame, &mut hop);
    assert!(hop.iter().all(|&s| s == 0.0));
}

#[test]
fn sample_applies_the_output_calibration() {
    let out = CvOutputConfig { full_scale_volts: 10.0, offset_volts: 0.002, ..Default::default() };
    assert!((cv_sample(1.002, &out) - 0.1).abs() < 1e-6);
    assert!(cv_sample(0.002, &out).abs() < 1e-6);
    assert_eq!(cv_sample(50.0, &out), 1.0);
    assert_eq!(cv_sample(-50.0, &out), -1.0);
}

#[test]
fn jacks_land_on_their_own_channels() {
    let cfg = assigned();
    let mut renderer = CvRenderer::default();
    let frame = CvFrame { pitch_volts: 2.0, velocity_volts: 3.0, ..Default::default() };
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    renderer.render(&cfg, &frame, &mut hop);
    let scale = CV_NOMINAL_FULL_SCALE_VOLTS;
    assert!((hop[0] - 2.0 / scale).abs() < 1e-6); // jack 3: pitch
    assert!((hop[1] - 3.0 / scale).abs() < 1e-6); // jack 4: velocity
    assert_eq!(hop[2], 0.0); // jack 5: trigger, no pick on this hop
    assert_eq!(hop[3], 0.0); // jack 6: unassigned
}

#[test]
fn test_voltage_overrides_the_signal() {
    let mut cfg = assigned();
    cfg.cv_mut(CvSignal::Pitch).test_volts = Some(1.0);
    cfg.cv_mut(CvSignal::Pitch).full_scale_volts = 9.5;
    cfg.cv_mut(CvSignal::Velocity).test_volts = Some(0.0);
    let mut renderer = CvRenderer::default();
    let frame = CvFrame { pitch_volts: 3.3, velocity_volts: 4.0, ..Default::default() };
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    renderer.render(&cfg, &frame, &mut hop);
    assert!((hop[0] * 9.5 - 1.0).abs() < 1e-6);
    assert_eq!(hop[1], 0.0);
    assert!((renderer.last_volts()[0] - 1.0).abs() < 1e-6);
}

#[test]
fn trigger_pulse_has_the_set_length() {
    let cfg = EngineConfig { trigger_ms: 5.0, ..assigned() };
    let mut renderer = CvRenderer::default();
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    let mut frame = CvFrame { trigger: true, ..Default::default() };
    let mut high = 0;
    for _ in 0..10 {
        renderer.render(&cfg, &frame, &mut hop);
        frame.trigger = false;
        high += hop.as_chunks::<CV_JACK_COUNT>().0.iter().filter(|f| f[2] > 0.0).count();
    }
    assert_eq!(high, 240); // 5 ms at 48 kHz
}

#[test]
fn retrigger_mid_pulse_gives_two_edges() {
    let cfg = EngineConfig { trigger_ms: 20.0, ..assigned() };
    let mut renderer = CvRenderer::default();
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    let mut trig = Vec::new();
    for h in 0..20 {
        let frame = CvFrame { trigger: h == 0 || h == 2, ..Default::default() };
        renderer.render(&cfg, &frame, &mut hop);
        trig.extend(hop.as_chunks::<CV_JACK_COUNT>().0.iter().map(|f| f[2]));
    }
    assert_eq!(rising_edges(&trig), 2);
}

#[test]
fn two_picks_on_the_same_note_give_two_triggers() {
    let signal =
        render_clean(48000.0, 1.2, &[pluck(0.1, 0.45, steady(110.0)), pluck(0.6, 0.5, steady(110.0))]);
    assert_eq!(rising_edges(&track_and_render(&signal, &assigned(), 5)), 2);
}

#[test]
fn velocity_holds_from_each_attack_until_the_next() {
    let plucks = [pluck_at(0.1, 0.45, steady(110.0), 0.08), pluck_at(0.6, 0.5, steady(110.0), 0.6)];
    let vel = track_and_render(&render_clean(48000.0, 1.2, &plucks), &assigned(), 4);
    let at = |s: f64| vel[(s * 48000.0) as usize];
    assert!(at(0.2) > 0.0);
    assert_eq!(at(0.58), at(0.2));
    assert!(at(0.7) > at(0.58));
    assert_eq!(at(1.15), at(0.7));
}

#[test]
fn pitch_follows_a_bend_without_steps() {
    let signal = render_clean(48000.0, 1.4, &[pluck(0.1, 1.2, bend(196.0, 200.0, 0.3, 0.6))]);
    let pitch = track_and_render(&signal, &assigned(), 3);
    let volts = |s: f64| pitch[(s * 48000.0) as usize] * CV_NOMINAL_FULL_SCALE_VOLTS;
    assert!((volts(0.25) - (196.0f32 / 55.0).log2()).abs() < 0.005);
    assert!((volts(1.0) - ((196.0f32 / 55.0).log2() + 2.0 / 12.0)).abs() < 0.005);
    let largest = pitch[16800..28800].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
    assert!(largest * CV_NOMINAL_FULL_SCALE_VOLTS < 8.0 / 1200.0);
}
