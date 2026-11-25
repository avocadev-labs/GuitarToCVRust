//! Opt-in check against real CoreAudio devices: `cargo test --release --test hardware_smoke --
//! --ignored --nocapture`. Devices come from G2CV_INPUT / G2CV_OUTPUT (default: the UCX II,
//! "Fireface"). Every CV row stays off, so the output carries only zeros.

use std::time::Duration;

use guitar_to_cv::audio::devices::{self, Direction};
use guitar_to_cv::audio::session::{Routing, Session};
use guitar_to_cv::model::cv_outputs::CvRuntime;
use guitar_to_cv::model::settings::Settings;

fn device(variable: &str, direction: Direction) -> Option<String> {
    let wanted = std::env::var(variable).unwrap_or_else(|_| "Fireface".into());
    devices::list(direction).into_iter().map(|d| d.name).find(|n| n.contains(&wanted))
}

#[test]
#[ignore = "needs audio hardware"]
fn streams_run_the_engine_and_render_cv() {
    let input = device("G2CV_INPUT", Direction::Input).expect("input device present");
    let output = device("G2CV_OUTPUT", Direction::Output);
    let channel = std::env::var("G2CV_CHANNEL").ok().and_then(|c| c.parse().ok()).unwrap_or(0);
    let routing =
        Routing { input_device: input.clone(), input_channel: channel, output_device: output.clone() };
    let mut session =
        Session::start(&routing, &Settings::default().engine_config(&CvRuntime::default())).expect("session");
    std::thread::sleep(Duration::from_secs(2));
    let t = session.telemetry();
    let expected = 2.0 * session.sample_rate as f64 / 128.0;
    println!(
        "  {input} @ {} Hz: {} hops in 2 s (expected ~{expected:.0}), peak {:.1} dBFS, worst hop {:.0} us",
        session.sample_rate, t.hops, t.input_peak_db, t.process_micros_max
    );
    assert!(t.hops as f64 > 0.8 * expected);
    assert!(!session.failed());
    if let Some(out) = session.output_telemetry() {
        println!("  {:?}: {} callbacks, {} ch, volts {:?}", output, out.callbacks, out.channels, out.volts);
        assert!(out.callbacks > 0);
        assert!(out.volts.iter().all(|v| *v == 0.0));
    }
}
