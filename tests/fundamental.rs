//! Tuner meter, ported from tests/test_fundamental.cpp.

use std::f64::consts::PI;

use guitar_to_cv::dsp::fundamental::FundamentalMeter;

const RATE: f64 = 48000.0;

/// A plucked string with stretched partials f_k = k f0 sqrt(1 + B k^2) and a weak fundamental.
fn inharmonic_string(f0: f64, b: f64, seconds: f64) -> Vec<f32> {
    (0..(seconds * RATE) as usize)
        .map(|n| {
            let t = n as f64 / RATE;
            let sum: f64 = (1..=8)
                .map(|k| {
                    let k = k as f64;
                    let weight = if k == 1.0 { 0.35 } else { 0.9 / k };
                    weight * (2.0 * PI * f0 * k * (1.0 + b * k * k).sqrt() * t).sin()
                })
                .sum();
            (0.25 * (-1.2 * t).exp() * sum) as f32
        })
        .collect()
}

fn cents_off(hz: f64, reference: f64) -> f64 {
    1200.0 * (hz / reference).log2()
}

#[test]
fn ignores_string_inharmonicity() {
    for rate_note in [30.87, 41.2, 55.0, 73.42, 98.0, 82.41, 110.0, 146.83, 196.0, 246.94, 329.63] {
        let f0 = rate_note * (-7.0f64 / 1200.0).exp2();
        let signal = inharmonic_string(f0, 3e-4, 1.5);
        let mut meter = FundamentalMeter::new(RATE);
        meter.push(&signal);
        let estimate = f0 * (9.0f64 / 1200.0).exp2(); // what the tracker would hand over
        let error = cents_off(meter.measure(estimate as f32) as f64, f0);
        println!("  tuner {rate_note:7.2} Hz: {error:+.3} cents");
        assert!(error.abs() < 0.5);
    }
}

#[test]
fn never_mixes_two_notes_after_restart() {
    let mut meter = FundamentalMeter::new(RATE);
    meter.push(&inharmonic_string(41.2 * (-20.0f64 / 1200.0).exp2(), 3e-4, 1.0));
    meter.restart();
    meter.push(&inharmonic_string(41.2, 3e-4, 0.8));
    assert!(cents_off(meter.measure(41.3) as f64, 41.2).abs() < 0.5);
}

#[test]
fn waits_for_enough_signal() {
    let mut meter = FundamentalMeter::new(RATE);
    meter.push(&inharmonic_string(41.2, 0.0, 0.05));
    assert_eq!(meter.measure(41.2), 0.0);
}
