//! Analog Synth mode (cv_mode Synth), ported from tests/test_articulation.cpp: the instrument
//! cases end to end through tracker -> to_cv -> articulation -> renderer, plus rule checks on
//! hand-made tracker output. Synthetic plucks: these do not prove real-string behaviour.

mod common;

use common::*;
use guitar_to_cv::config::{CV_FIRST_JACK, CV_JACK_COUNT, CvMode, CvSignal, EngineConfig, HOP};
use guitar_to_cv::dsp::articulation::Articulator;
use guitar_to_cv::dsp::cv::{CvFrame, to_cv};
use guitar_to_cv::dsp::cv_render::CvRenderer;
use guitar_to_cv::dsp::tracker::{Tracker, TrackerOutput};

const RATE: f64 = 48000.0;
const PITCH_JACK: usize = 3;
const VELOCITY_JACK: usize = 4;
const GATE_JACK: usize = 5;

/// Every jack's volts across the rendered hops, sample by sample.
#[derive(Default)]
struct Voice {
    pitch: Vec<f32>,
    gate: Vec<f32>,
    velocity: Vec<f32>,
}

fn at(line: &[f32], s: f64) -> f32 {
    line[(s * RATE) as usize]
}

impl Voice {
    fn gate_high(&self, s: f64) -> bool {
        at(&self.gate, s) > 2.5
    }
    fn rising_edges(&self) -> Vec<usize> {
        (1..self.gate.len()).filter(|&i| self.gate[i] > 2.5 && self.gate[i - 1] <= 2.5).collect()
    }
    fn first_low_after(&self, from_s: f64) -> usize {
        ((from_s * RATE) as usize..self.gate.len()).find(|&i| self.gate[i] <= 2.5).unwrap_or(self.gate.len())
    }
}

fn synth_config() -> EngineConfig {
    let mut cfg = bass();
    cfg.sample_rate = RATE;
    cfg.cv_mode = CvMode::Synth;
    cfg.cv_mut(CvSignal::Pitch).jack = PITCH_JACK;
    cfg.cv_mut(CvSignal::Velocity).jack = VELOCITY_JACK;
    cfg.cv_mut(CvSignal::Trigger).jack = GATE_JACK;
    for row in &mut cfg.cv_out {
        row.full_scale_volts = 10.0; // sample x 10 = volts
    }
    cfg
}

fn push_hop(voice: &mut Voice, hop: &[f32]) {
    for frame in hop.as_chunks::<CV_JACK_COUNT>().0.iter() {
        voice.pitch.push(frame[PITCH_JACK - CV_FIRST_JACK] * 10.0);
        voice.velocity.push(frame[VELOCITY_JACK - CV_FIRST_JACK] * 10.0);
        voice.gate.push(frame[GATE_JACK - CV_FIRST_JACK] * 10.0);
    }
}

/// Runs the live chain over a signal.
fn play(signal: &TestSignal, cfg: &EngineConfig) -> Voice {
    let mut tracker = Tracker::new(cfg);
    let mut articulator = Articulator::default();
    let mut renderer = CvRenderer::default();
    let hop_ms = (1000.0 * HOP as f64 / cfg.sample_rate) as f32;
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    let mut voice = Voice::default();
    for block in signal.samples.as_chunks::<HOP>().0.iter() {
        let out = tracker.process(block);
        let mut frame = to_cv(&out, cfg);
        if cfg.cv_mode == CvMode::Synth {
            articulator.process(cfg, &out, &mut frame, hop_ms);
        }
        renderer.render(cfg, &frame, &mut hop);
        push_hop(&mut voice, &hop);
    }
    voice
}

fn volts_for(hz: f64) -> f32 {
    (hz / 55.0).log2() as f32
}

const TEN_CENTS: f32 = 10.0 / 1200.0;

fn near(actual: f32, expected: f32, tolerance: f32) -> bool {
    (actual - expected).abs() <= tolerance
}

fn gate_latency_ms(voice: &Voice, pluck_s: f64) -> f64 {
    voice.rising_edges().first().map_or(1e9, |&e| 1000.0 * (e as f64 / RATE - pluck_s))
}

#[test]
fn low_e_opens_one_gate_at_its_pitch() {
    let voice = play(&render_clean(RATE, 1.0, &[pluck_at(0.1, 0.8, steady(41.20), 0.45)]), &synth_config());
    assert_eq!(voice.rising_edges().len(), 1);
    let latency = gate_latency_ms(&voice, 0.1);
    println!("  low E gate latency {latency:.1} ms after the pluck (algorithm only)");
    assert!(latency < 60.0);
    assert!(near(at(&voice.pitch, 0.5), volts_for(41.20), TEN_CENTS));
    assert!(at(&voice.velocity, 0.5) > 1.0);
}

#[test]
fn low_b_is_tracked_on_a_five_string() {
    let voice = play(&render_clean(RATE, 1.0, &[pluck_at(0.1, 0.8, steady(30.87), 0.45)]), &synth_config());
    assert_eq!(voice.rising_edges().len(), 1);
    println!("  low B gate latency {:.1} ms (algorithm only)", gate_latency_ms(&voice, 0.1));
    assert!(voice.gate_high(0.5));
    assert!(near(at(&voice.pitch, 0.5), volts_for(30.87), TEN_CENTS));
}

#[test]
fn sustained_note_keeps_the_gate_through_its_decay() {
    let voice = play(&render_clean(RATE, 2.0, &[pluck_at(0.1, 1.7, steady(55.0), 0.45)]), &synth_config());
    assert_eq!(voice.rising_edges().len(), 1);
    let first_low = voice.first_low_after(0.2);
    assert!(first_low > (1.78 * RATE) as usize && first_low < (1.90 * RATE) as usize);
}

#[test]
fn muted_note_closes_the_gate_promptly() {
    let voice = play(&render_clean(RATE, 1.0, &[pluck_at(0.1, 0.4, steady(73.42), 0.45)]), &synth_config());
    let close_s = voice.first_low_after(0.2) as f64 / RATE;
    println!("  mute -> gate low after {:.1} ms", 1000.0 * (close_s - 0.5));
    assert!(close_s > 0.48 && close_s < 0.58);
    // The release keeps the note's pitch and level.
    let last_open_s = close_s - 1.0 / RATE;
    assert_eq!(at(&voice.pitch, 0.8), at(&voice.pitch, last_open_s));
    assert_eq!(at(&voice.velocity, 0.8), at(&voice.velocity, last_open_s));
}

#[test]
fn two_plucks_on_one_fret_give_two_attacks() {
    let plucks = [pluck_at(0.1, 0.52, steady(55.0), 0.45), pluck_at(0.6, 0.6, steady(55.0), 0.45)];
    let voice = play(&render_clean(RATE, 1.4, &plucks), &synth_config());
    let edges = voice.rising_edges();
    assert_eq!(edges.len(), 2);
    assert!(voice.gate_high(0.55));
    let second_s = edges[1] as f64 / RATE;
    println!("  re-pick attack {:.1} ms after the pick", 1000.0 * (second_s - 0.6));
    assert!(second_s > 0.6 && second_s < 0.66);
    let low = (edges[0]..edges[1]).filter(|&i| voice.gate[i] <= 2.5).count();
    println!("  re-pick gate low for {:.1} ms", 1000.0 * low as f64 / RATE);
    assert!(low < (0.030 * RATE) as usize);
    assert!(near(at(&voice.pitch, 0.9), volts_for(55.0), TEN_CENTS));
}

#[test]
fn repick_an_octave_up_while_ringing_lands_on_the_new_note() {
    let plucks = [pluck_at(0.1, 0.52, steady(41.20), 0.45), pluck_at(0.6, 0.7, steady(82.41), 0.45)];
    let voice = play(&render_clean(RATE, 1.4, &plucks), &synth_config());
    assert_eq!(voice.rising_edges().len(), 2);
    assert!(near(at(&voice.pitch, 0.75), volts_for(82.41), TEN_CENTS));
}

#[test]
fn slide_moves_pitch_without_retriggering() {
    let voice =
        play(&render_clean(RATE, 1.4, &[pluck(0.1, 1.2, bend(55.0, 500.0, 0.3, 0.6))]), &synth_config());
    assert_eq!(voice.rising_edges().len(), 1);
    assert!(near(at(&voice.pitch, 0.3), volts_for(55.0), TEN_CENTS));
    assert!(near(at(&voice.pitch, 1.1), volts_for(55.0) + 5.0 / 12.0, TEN_CENTS));
    let middle = at(&voice.pitch, 0.6); // passes through, not stepped at the end
    assert!(middle > volts_for(55.0) + 1.0 / 12.0 && middle < volts_for(55.0) + 4.9 / 12.0);
}

#[test]
fn soft_and_hard_plucks_alternate_the_velocity() {
    let plucks: Vec<Pluck> = (0..4)
        .map(|i| pluck_at(0.1 + 0.5 * i as f64, 0.4, steady(55.0), if i % 2 == 1 { 0.6 } else { 0.06 }))
        .collect();
    let voice = play(&render_clean(RATE, 2.2, &plucks), &synth_config());
    assert_eq!(voice.rising_edges().len(), 4);
    let (soft1, hard1) = (at(&voice.velocity, 0.4), at(&voice.velocity, 0.9));
    let (soft2, hard2) = (at(&voice.velocity, 1.4), at(&voice.velocity, 1.9));
    println!("  velocity soft {soft1:.2} / hard {hard1:.2} / soft {soft2:.2} / hard {hard2:.2} V");
    assert!(hard1 > soft1 + 1.0 && hard2 > soft2 + 1.0);
    assert!((soft1 - soft2).abs() < 0.3 && (hard1 - hard2).abs() < 0.3);
    assert_eq!(at(&voice.velocity, 0.58), soft1);
}

#[test]
fn tune_offset_shifts_only_the_pitch() {
    let cfg = EngineConfig { tune_semitones: 1.5, ..synth_config() };
    let voice = play(&render_clean(RATE, 0.8, &[pluck(0.1, 0.6, steady(55.0))]), &cfg);
    assert!(near(at(&voice.pitch, 0.4), 1.5 / 12.0, TEN_CENTS));
}

#[test]
fn dfam_mode_still_sends_a_pulse_per_pick() {
    let cfg = EngineConfig { cv_mode: CvMode::Dfam, ..synth_config() };
    let voice = play(&render_clean(RATE, 1.0, &[pluck(0.1, 0.8, steady(55.0))]), &cfg);
    assert_eq!(voice.rising_edges().len(), 1);
    assert!(!voice.gate_high(0.5));
}

// ---- rules on hand-made tracker output ----

fn note(hz: f32, env_db: f32, gate: bool, onset: bool, velocity: f32) -> TrackerOutput {
    TrackerOutput { hz, env_db, expr_db: env_db, gate, onset, velocity, ..Default::default() }
}

fn held(hz: f32, env_db: f32, gate: bool) -> TrackerOutput {
    note(hz, env_db, gate, false, 0.5)
}

struct Rig {
    cfg: EngineConfig,
    articulator: Articulator,
    hop_ms: f32,
}

impl Rig {
    fn new() -> Self {
        Self { cfg: synth_config(), articulator: Articulator::default(), hop_ms: 2.6667 }
    }
    fn step(&mut self, out: TrackerOutput) -> CvFrame {
        let mut frame = to_cv(&out, &self.cfg);
        self.articulator.process(&self.cfg, &out, &mut frame, self.hop_ms);
        frame
    }
}

#[test]
fn holds_pitch_through_a_brief_tail_octave_error() {
    let mut rig = Rig::new();
    rig.step(note(41.2, -20.0, true, true, 0.5));
    for _ in 0..150 {
        rig.step(held(41.2, -25.0, true));
    }
    let mut frame = CvFrame::default();
    for _ in 0..22 {
        frame = rig.step(held(82.4, -30.0, true));
    }
    assert!(near(frame.pitch_volts, volts_for(41.2), 1e-4));
    for _ in 0..20 {
        frame = rig.step(held(82.4, -32.0, false));
    }
    assert!(near(frame.pitch_volts, volts_for(41.2), 1e-4));
    assert!(frame.gate_volts > 0.0);
    for _ in 0..60 {
        frame = rig.step(held(82.4, -30.0, true));
    }
    assert!(near(frame.pitch_volts, volts_for(82.4), 1e-4));
}

#[test]
fn gate_does_not_chatter_around_the_close_level() {
    let mut rig = Rig::new();
    rig.step(note(55.0, -20.0, true, true, 0.5));
    let mut level = -20.0f32;
    while level > -44.0 {
        rig.step(held(55.0, level, true));
        level -= 15.0 * rig.hop_ms * 0.001;
    }
    let always_open = (0..200).all(|i| {
        let level = if (i / 3) % 2 == 1 { -48.0 } else { -44.0 };
        rig.step(held(55.0, level, false)).gate_volts > 0.0
    });
    assert!(always_open);
    let mut frame = CvFrame::default();
    for _ in 0..12 {
        frame = rig.step(held(55.0, -50.0, false));
    }
    assert_eq!(frame.gate_volts, 0.0);
}

#[test]
fn mute_detector_ignores_natural_decay_and_catches_a_mute() {
    let mut rig = Rig::new();
    rig.step(note(55.0, -10.0, true, true, 0.5));
    let mut level = -10.0f32;
    let mut open = true;
    for _ in 0..375 {
        level -= 15.0 * rig.hop_ms * 0.001;
        open &= rig.step(held(55.0, level, true)).gate_volts > 0.0;
    }
    assert!(open);
    let mut hops_to_close = 0;
    while rig.step(held(55.0, level, true)).gate_volts > 0.0 && hops_to_close < 100 {
        level -= 0.77;
        hops_to_close += 1;
    }
    assert!((hops_to_close as f32) * rig.hop_ms < 60.0);
    assert_eq!(rig.step(held(55.0, level, true)).gate_volts, 0.0);
}

#[test]
fn repick_waits_for_its_pitch_then_drops_the_gate_for_retrig_ms() {
    let mut rig = Rig::new();
    rig.cfg.retrigger_ms = 2.0;
    let mut renderer = CvRenderer::default();
    let mut hop = vec![0.0f32; HOP * CV_JACK_COUNT];
    let mut voice = Voice::default();
    let mut run = |rig: &mut Rig, out: TrackerOutput| {
        let frame = rig.step(out);
        renderer.render(&rig.cfg, &frame, &mut hop);
        push_hop(&mut voice, &hop);
    };
    run(&mut rig, note(55.0, -20.0, true, true, 0.3));
    for _ in 0..50 {
        run(&mut rig, note(55.0, -25.0, true, false, 0.3));
    }
    let repick = 51 * HOP;
    run(&mut rig, note(55.0, -15.0, false, true, 0.8));
    run(&mut rig, note(55.0, -15.0, false, false, 0.8));
    run(&mut rig, note(73.42, -15.0, true, false, 0.8));
    for _ in 0..10 {
        run(&mut rig, note(73.42, -16.0, true, false, 0.8));
    }
    let lows: Vec<usize> = (repick..voice.gate.len()).filter(|&i| voice.gate[i] <= 2.5).collect();
    assert_eq!(lows.len(), 96); // 2 ms at 48 kHz, one gap only
    let first_low = lows[0];
    assert_eq!(first_low, repick + 2 * HOP);
    assert!(voice.gate[repick + 10] > 2.5);
    assert!(near(voice.pitch[first_low], volts_for(73.42), 1e-4));
    assert!(near(voice.pitch[first_low - 1], volts_for(55.0), 1e-4));
}

#[test]
fn repick_with_no_confirmed_pitch_retriggers_after_the_wait() {
    let mut rig = Rig::new();
    rig.step(note(55.0, -20.0, true, true, 0.5));
    for _ in 0..50 {
        rig.step(held(55.0, -25.0, true));
    }
    let mut hops = 0;
    let mut retriggered = rig.step(note(55.0, -15.0, false, true, 0.5)).retrigger;
    while !retriggered && hops < 50 {
        retriggered = rig.step(held(55.0, -15.0, false)).retrigger;
        hops += 1;
    }
    assert!(retriggered);
    let waited = (hops + 1) as f32 * rig.hop_ms;
    assert!(waited >= rig.cfg.retrigger_wait_ms);
    assert!(waited < rig.cfg.retrigger_wait_ms + rig.hop_ms + 0.01);
}
