//! Hostile input (NaN, Inf, clipping) must never put a non-finite value on a CV jack.

use guitar_to_cv::config::{CV_JACK_COUNT, CvSignal, EngineConfig, HOP};
use guitar_to_cv::dsp::cv_render::CvRenderer;
use guitar_to_cv::engine::processor::Processor;

fn run(block_for: impl Fn(usize) -> f32) {
    let mut cfg = EngineConfig::default();
    cfg.cv_mut(CvSignal::Pitch).jack = 3;
    cfg.cv_mut(CvSignal::Velocity).jack = 4;
    cfg.cv_mut(CvSignal::Trigger).jack = 5;
    let mut processor = Processor::new(cfg.sample_rate);
    let mut renderer = CvRenderer::default();
    let mut out = vec![0.0f32; HOP * CV_JACK_COUNT];
    for hop in 0..400 {
        let block: Vec<f32> = (0..HOP).map(|i| block_for(hop * HOP + i)).collect();
        let result = processor.process(&cfg, &block);
        renderer.render(&cfg, &result.cv, &mut out);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0), "non-finite CV at hop {hop}");
    }
}

#[test]
fn nan_input_never_reaches_the_cv_jacks() {
    run(|n| if n > 20000 && n < 20500 { f32::NAN } else { (n as f32 * 0.03).sin() * 0.5 });
}

#[test]
fn infinite_input_never_reaches_the_cv_jacks() {
    run(|n| if n > 20000 && n < 20500 { f32::INFINITY } else { (n as f32 * 0.03).sin() * 0.5 });
}

#[test]
fn full_scale_clipping_stays_finite() {
    run(|n| if (n / 40) % 2 == 0 { 1.0 } else { -1.0 });
}
