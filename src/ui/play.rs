//! Play tab: the note being played in big letters with its cents (display only, the CV is
//! never quantised), a pitch trail, and the metronome.

use eframe::egui::{self, Color32, Pos2, RichText, Sense, Stroke, Vec2};

use super::app::GuitarToCvApp;
use super::widgets::{AMBER, DIM, GREEN, TRACK, lamp};
use crate::config::{BPM_RANGE, PLAY_TRAIL_SECONDS};
use crate::model::metronome::clamp_bpm;
use crate::model::notes::{nearest_note, note_name};

const TRAIL_SEMITONES: f32 = 12.0;

pub fn show(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    let t = app.telemetry;
    ui.columns(2, |columns| {
        let ui = &mut columns[0];
        let note = if t.hz > 0.0 { nearest_note(t.hz) } else { None };
        let color = if t.gate { GREEN } else { DIM };
        let (name, cents) = match note {
            Some((midi, cents)) => (note_name(midi), format!("{cents:+.0} ¢")),
            None => ("—".to_string(), String::new()),
        };
        ui.label(RichText::new(name).size(150.0).strong().color(color));
        ui.label(RichText::new(cents).size(44.0).color(color));
        ui.label(
            RichText::new(if t.hz > 0.0 { format!("{:.2} Hz", t.hz) } else { String::new() }).color(DIM),
        );
        ui.add_space(8.0);
        lamp(ui, t.gate, GREEN, "Gate");
        ui.horizontal(|ui| {
            ui.label("Pick");
            ui.add(egui::ProgressBar::new(t.velocity).desired_width(200.0));
        });

        metronome(app, &mut columns[1]);
    });
    ui.add_space(10.0);
    trail(app, ui);
    ui.label(
        RichText::new("Green = your pitch while the gate is open. Note name and cents are display only.")
            .color(DIM),
    );
}

fn metronome(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    ui.heading("Metronome");
    let m = &mut app.settings.metronome;
    ui.horizontal(|ui| {
        if ui.button(RichText::new("−").size(26.0)).clicked() {
            m.bpm = clamp_bpm(m.bpm - 1.0);
        }
        ui.label(RichText::new(format!("{:.0}", m.bpm)).size(64.0).strong());
        if ui.button(RichText::new("+").size(26.0)).clicked() {
            m.bpm = clamp_bpm(m.bpm + 1.0);
        }
        ui.label("BPM");
    });
    ui.add(egui::Slider::new(&mut m.bpm, BPM_RANGE.0..=BPM_RANGE.1).step_by(1.0).show_value(false));
    let per_bar = m.per_bar;
    ui.horizontal(|ui| {
        let running = app.click.is_some();
        let label = if running { "Stop" } else { "Start" };
        if ui.add_sized([90.0, 34.0], egui::Button::new(label).selected(running)).clicked() {
            app.toggle_metronome();
        }
        if ui.add_sized([70.0, 34.0], egui::Button::new("Tap")).clicked() {
            app.tap();
        }
    });
    beat_lamps(ui, app.current_beat(), per_bar);
    let m = &mut app.settings.metronome;
    ui.add(egui::Slider::new(&mut m.per_bar, 1..=12).text("beats per bar"));
    ui.add(egui::Slider::new(&mut m.volume, 0.0..=1.0).text("click volume"));
    ui.label(
        RichText::new("Space start/stop · T tap · Up/Down tempo. The click plays on the system output.")
            .color(DIM),
    );
    if let Some(error) = &app.click_error {
        ui.colored_label(AMBER, error);
    }
}

fn beat_lamps(ui: &mut egui::Ui, current: Option<u32>, per_bar: u32) {
    let width = ui.available_width().min(360.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let gap = 6.0;
    let each = (width - gap * (per_bar as f32 - 1.0)) / per_bar as f32;
    for beat in 0..per_bar {
        let left = rect.left() + beat as f32 * (each + gap);
        let lamp = egui::Rect::from_min_size(Pos2::new(left, rect.top()), Vec2::new(each, rect.height()));
        let color = match current {
            Some(b) if b == beat && beat == 0 => AMBER,
            Some(b) if b == beat => GREEN,
            _ => TRACK,
        };
        ui.painter().rect_filled(lamp, 7.0, color);
    }
}

/// The last few seconds of pitch, centred on the newest note, semitone lines for reference.
fn trail(app: &GuitarToCvApp, ui: &mut egui::Ui) {
    let height = ui.available_height().clamp(120.0, 260.0) - 24.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, Color32::from_rgb(0x16, 0x19, 0x1d));
    let Some(&(now, _, _, _)) = app.trail.back() else { return };
    let centre = app
        .trail
        .iter()
        .rev()
        .find(|p| p.2 && p.1 > 0.0)
        .map_or(52.0, |p| 69.0 + 12.0 * (p.1 / 440.0).log2());
    let y_of = |midi: f32| rect.center().y - (midi - centre) / TRAIL_SEMITONES * rect.height() * 0.5;
    let x_of = |time: f64| rect.right() - ((now - time) / PLAY_TRAIL_SECONDS) as f32 * rect.width();
    for semitone in -(TRAIL_SEMITONES as i32)..=(TRAIL_SEMITONES as i32) {
        let y = y_of(centre.round() + semitone as f32);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, TRACK),
        );
    }
    for &(time, hz, gate, velocity) in &app.trail {
        if gate && hz > 0.0 {
            let midi = 69.0 + 12.0 * (hz / 440.0).log2();
            painter.circle_filled(Pos2::new(x_of(time), y_of(midi)), 1.5 + 3.0 * velocity, GREEN);
        }
    }
}
