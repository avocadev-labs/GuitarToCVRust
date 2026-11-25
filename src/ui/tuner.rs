//! Tuner tab: Guitar 6 / Bass 4 / Bass 5. The mode also sets the engine's pitch range. Reads
//! the first partial (exact on inharmonic strings) once the note settles.

use eframe::egui::{self, RichText};

use super::app::GuitarToCvApp;
use super::widgets::{AMBER, DIM, GREEN, cents_meter};
use crate::config::{TUNER_IN_TUNE_CENTS, TUNER_METER_CENTS};
use crate::model::notes::{cents_between, midi_hz, note_name};
use crate::model::tuner::{TUNER_MODES, nearest_string};

pub fn show(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        for mode in TUNER_MODES {
            if ui
                .selectable_label(app.settings.tuner_mode == mode, RichText::new(mode.name()).size(18.0))
                .clicked()
                && app.settings.tuner_mode != mode
            {
                app.settings.tuner_mode = mode;
                app.tuner_lock = None;
            }
        }
    });
    let t = app.telemetry;
    let (hz, source) = if t.fundamental_hz > 0.0 {
        (t.fundamental_hz, "first partial")
    } else if t.gate && t.hz > 0.0 {
        (t.hz, "settling...")
    } else {
        (0.0, "")
    };
    let mode = app.settings.tuner_mode;
    let strings = mode.strings();
    let target = app.tuner_lock.or_else(|| nearest_string(mode, hz));
    let cents = target.filter(|_| hz > 0.0).map(|i| cents_between(hz, midi_hz(strings[i])));
    let tuned = cents.is_some_and(|c| c.abs() <= TUNER_IN_TUNE_CENTS);

    ui.add_space(12.0);
    ui.vertical_centered(|ui| {
        let name = target.map_or("—".to_string(), |i| note_name(strings[i]));
        let color = if tuned {
            GREEN
        } else if cents.is_some() {
            AMBER
        } else {
            DIM
        };
        ui.label(RichText::new(name).size(120.0).strong().color(color));
        let reading = cents.map_or(String::new(), |c| format!("{c:+.1} ¢   {hz:.2} Hz"));
        ui.label(RichText::new(reading).size(34.0).color(color));
        ui.label(RichText::new(source).color(DIM));
    });
    ui.add_space(8.0);
    cents_meter(ui, cents, TUNER_METER_CENTS, TUNER_IN_TUNE_CENTS);
    ui.add_space(12.0);
    ui.columns(strings.len(), |columns| {
        for (i, (column, &midi)) in columns.iter_mut().zip(strings).enumerate() {
            let label = if app.tuner_lock == Some(i) {
                format!("{} (locked)", note_name(midi))
            } else {
                note_name(midi)
            };
            let button = egui::Button::new(RichText::new(label).size(22.0)).selected(target == Some(i));
            if column.add_sized([column.available_width(), 48.0], button).clicked() {
                app.tuner_lock = if app.tuner_lock == Some(i) { None } else { Some(i) };
            }
        }
    });
    ui.label(
        RichText::new(
            "The nearest string is picked automatically. Click a string to lock it, click again to unlock.",
        )
        .color(DIM),
    );
}
