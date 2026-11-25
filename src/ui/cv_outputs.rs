//! CV Outputs tab: mode, jack per row, enable, 0/1/3 V tests, live volts, calibration and the
//! articulation settings. Every row starts OFF.

use eframe::egui::{self, RichText};

use super::app::GuitarToCvApp;
use super::widgets::{AMBER, DIM, GREEN, RED};
use crate::config::{
    CALIBRATION_TEST_VOLTS, CV_FIRST_JACK, CV_JACK_COUNT, CV_NOMINAL_FULL_SCALE_VOLTS, CV_SIGNALS, CvMode,
    CvSignal, TEST_VOLTS, param,
};
use crate::model::calibration::{Calibration, from_one_reading, from_two_readings};
use crate::model::cv_outputs::{mode_name, signal_name};

/// Typed multimeter readings, per row, until Apply.
#[derive(Default, Clone)]
pub struct CalibrationEntry {
    pub at_1v: String,
    pub at_0v: String,
}

const TOTALMIX_NOTE: &str = "TotalMix owns the UCX II's mixer; this app never changes it. For each jack you use, \
route the matching playback channel (Playback 3 to AN3 ... Playback 6 to AN6) to its analog output at 0 dB, with \
nothing else mixed onto that output, set AN3–AN6 to +19 dBu, and never route these playbacks to outputs 1/2 \
(the monitors). Nominal full scale is 9.76 V and uncalibrated: calibrate each row before playing a VCO.";

pub fn show(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    ui.label(RichText::new(TOTALMIX_NOTE).color(AMBER));
    ui.add_space(6.0);
    if let Some(error) = &app.cv_error {
        ui.colored_label(RED, error);
    }
    output_status(app, ui);
    ui.horizontal(|ui| {
        ui.label("Mode");
        for mode in [CvMode::Dfam, CvMode::Synth] {
            if ui.selectable_label(app.settings.cv.mode == mode, mode_name(mode)).clicked() {
                let result = app.settings.cv.set_mode(&app.runtime, mode);
                app.report_cv(result);
            }
        }
        if ui.button(RichText::new("All outputs OFF").color(RED)).clicked() {
            app.all_outputs_off();
        }
    });
    ui.add_space(6.0);
    egui::Grid::new("cv_rows").num_columns(6).spacing([14.0, 8.0]).striped(true).show(ui, |ui| {
        for heading in ["Row", "Jack", "Output", "Test", "Now", "Calibration"] {
            ui.label(RichText::new(heading).color(DIM));
        }
        ui.end_row();
        for signal in CV_SIGNALS {
            row(app, ui, signal);
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    calibration(app, ui);
    ui.add_space(8.0);
    articulation(app, ui);
}

fn output_status(app: &GuitarToCvApp, ui: &mut egui::Ui) {
    match app.out_telemetry {
        Some(out) if out.channels < CV_FIRST_JACK - 1 + CV_JACK_COUNT => {
            ui.colored_label(
                RED,
                format!(
                    "The output device has only {} channels: jacks above {} are silent.",
                    out.channels, out.channels
                ),
            );
        }
        Some(out) => {
            ui.label(
                RichText::new(format!("CV output: {} ch at {} Hz", out.channels, out.sample_rate)).color(DIM),
            );
        }
        None => {
            ui.colored_label(AMBER, "No CV output stream (choose an output device on the Monitor tab).");
        }
    }
}

fn row(app: &mut GuitarToCvApp, ui: &mut egui::Ui, signal: CvSignal) {
    let i = signal as usize;
    let mode = app.settings.cv.mode;
    ui.label(RichText::new(signal_name(mode, signal)).strong());

    let jack = app.settings.cv.jacks()[i];
    let mut chosen = jack;
    egui::ComboBox::from_id_salt(("jack", i)).selected_text(format!("AN{jack}")).width(70.0).show_ui(
        ui,
        |ui| {
            for candidate in CV_FIRST_JACK..CV_FIRST_JACK + CV_JACK_COUNT {
                ui.selectable_value(&mut chosen, candidate, format!("AN{candidate}"));
            }
        },
    );
    if chosen != jack {
        let result = app.settings.cv.set_jack(&app.runtime, signal, chosen);
        app.report_cv(result);
    }

    let mut on = app.runtime.enabled[i];
    let label = RichText::new(if on { "ON" } else { "OFF" }).color(if on { GREEN } else { DIM });
    if ui.toggle_value(&mut on, label).changed() {
        let result = app.runtime.set_enabled(&app.settings.cv, signal, on);
        app.report_cv(result);
    }

    ui.horizontal(|ui| {
        let current = app.runtime.tests[i];
        if ui.selectable_label(current.is_none(), "Off").clicked() {
            let result = app.runtime.set_test(signal, None);
            app.report_cv(result);
        }
        for volts in TEST_VOLTS {
            if ui.selectable_label(current == Some(volts), format!("{volts:.0} V")).clicked() {
                let result = app.runtime.set_test(signal, Some(volts));
                app.report_cv(result);
            }
        }
    });

    let now = app.out_telemetry.filter(|_| app.runtime.enabled[i]).map(|out| out.volts[jack - CV_FIRST_JACK]);
    ui.label(now.map_or("—".to_string(), |v| format!("{v:+.3} V")));

    let cal = app.settings.cv.calibration[i];
    ui.label(RichText::new(format!("{:.3} V FS, {:+.4} V", cal.scale, cal.offset)).color(DIM));
}

fn calibration(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    egui::CollapsingHeader::new("Calibrate with a multimeter").default_open(false).show(ui, |ui| {
        ui.label(RichText::new(
            "Measure at the synth end of the TS cable you will use. 1) Switch the row ON. 2) Send 1.000 V. \
             3) Type the reading and Apply. For the offset too, also send 0 V and type that reading. Repeat once.",
        ).color(DIM));
        for signal in CV_SIGNALS {
            let i = signal as usize;
            ui.horizontal(|ui| {
                ui.label(RichText::new(signal_name(app.settings.cv.mode, signal)).strong());
                if ui.button(format!("Send {CALIBRATION_TEST_VOLTS:.3} V")).clicked() {
                    let result = app.runtime.set_test(signal, Some(CALIBRATION_TEST_VOLTS));
                    app.report_cv(result);
                }
                ui.label("read at 1 V");
                ui.add(egui::TextEdit::singleline(&mut app.calibration_entries[i].at_1v).desired_width(70.0));
                ui.label("at 0 V (optional)");
                ui.add(egui::TextEdit::singleline(&mut app.calibration_entries[i].at_0v).desired_width(70.0));
                if ui.button("Apply").clicked() {
                    let result = apply_reading(app, i);
                    app.report_cv(result);
                }
                if ui.button("Reset").clicked() {
                    app.settings.cv.calibration[i] = Calibration { scale: CV_NOMINAL_FULL_SCALE_VOLTS, offset: 0.0 };
                }
            });
        }
    });
}

fn parse_volts(text: &str) -> Result<Option<f32>, String> {
    let text = text.trim().replace(',', ".");
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<f32>().map(Some).map_err(|_| format!("\"{text}\" is not a voltage"))
}

fn apply_reading(app: &mut GuitarToCvApp, i: usize) -> Result<(), String> {
    let entry = app.calibration_entries[i].clone();
    let at_1v = parse_volts(&entry.at_1v)?.ok_or("type the reading taken at 1 V")?;
    let cal = app.settings.cv.calibration[i];
    let updated = match parse_volts(&entry.at_0v)? {
        Some(at_0v) => from_two_readings(cal, at_0v, at_1v)?,
        None => from_one_reading(cal, CALIBRATION_TEST_VOLTS, at_1v)?,
    };
    app.settings.cv.calibration[i] = updated;
    app.calibration_entries[i] = CalibrationEntry::default();
    Ok(())
}

fn setting_slider(ui: &mut egui::Ui, value: &mut f32, key: &str, label: &str, step: f64) {
    if let Some(def) = param(key) {
        ui.add(egui::Slider::new(value, def.min..=def.max).step_by(step).text(label));
    }
}

fn articulation(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    let cv = &mut app.settings.cv;
    setting_slider(ui, &mut cv.tune_st, "tune_st", "Tune (semitones, both modes)", 0.01);
    match cv.mode {
        CvMode::Dfam => setting_slider(ui, &mut cv.trig_ms, "trig_ms", "Trigger length (ms)", 0.5),
        CvMode::Synth => {
            setting_slider(ui, &mut cv.retrig_ms, "retrig_ms", "Retrigger low (ms)", 0.5);
            setting_slider(ui, &mut cv.retrig_wait_ms, "retrig_wait_ms", "Re-pick wait (ms)", 1.0);
            setting_slider(ui, &mut cv.mute_drop_db, "mute_drop_db", "Mute drop (dB, 0 = off)", 0.5);
        }
    }
}
