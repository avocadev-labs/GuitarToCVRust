//! Monitor tab: device and channel choice, input level, engine figures.

use eframe::egui::{self, RichText};

use super::app::GuitarToCvApp;
use super::widgets::{AMBER, DIM, GREEN, level_bar};
use crate::config::{PREFERRED_SAMPLE_RATE, param};

pub fn show(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    devices(app, ui);
    ui.separator();
    let t = app.telemetry;
    ui.heading("Input level");
    ui.label(format!("Peak {:6.1} dBFS", t.input_peak_db));
    level_bar(ui, t.input_peak_db, -90.0, 0.0, None, GREEN);
    ui.label(format!("Envelope {:6.1} dBFS (amber line = gate opens)", t.env_db));
    level_bar(ui, t.env_db, -90.0, 0.0, Some(app.settings.gate_on_db), GREEN);
    if let Some(def) = param("gate_on_db") {
        ui.add(
            egui::Slider::new(&mut app.settings.gate_on_db, def.min..=def.max)
                .step_by(0.5)
                .text("gate opens at (dBFS)"),
        );
    }
    ui.label(RichText::new("Input gain and Hi-Z are set on the UCX front panel or in TotalMix; this app does not change them.").color(DIM));
    ui.separator();
    egui::Grid::new("figures").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
        let rows = [
            ("Pitch", format!("{:.2} Hz (raw {:.2}, clarity {:.2})", t.hz, t.raw_hz, t.clarity)),
            ("Tuner reading", format!("{:.3} Hz", t.fundamental_hz)),
            ("Analysis latency", format!("{:.1} ms", t.latency_ms)),
            (
                "CV pitch / gate / velocity",
                format!(
                    "{:+.4} V / {:.1} V / {:.2} V",
                    t.cv_pitch_volts, t.cv_gate_volts, t.cv_velocity_volts
                ),
            ),
            ("Picks / retriggers", format!("{} / {}", t.onsets, t.retriggers)),
            (
                "Processing",
                format!("{:.0} µs per hop, worst {:.0} µs", t.process_micros, t.process_micros_max),
            ),
            ("Hops", format!("{}", t.hops)),
        ];
        for (name, value) in rows {
            ui.label(RichText::new(name).color(DIM));
            ui.label(value);
            ui.end_row();
        }
    });
}

fn devices(app: &mut GuitarToCvApp, ui: &mut egui::Ui) {
    ui.heading("Audio interface");
    let mut routing_changed = false;
    egui::Grid::new("devices").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label("Input device");
        let current = app.active_input.clone().unwrap_or_default();
        egui::ComboBox::from_id_salt("input_device").selected_text(&current).width(320.0).show_ui(ui, |ui| {
            for device in &app.input_devices {
                let label = format!("{} ({} ch, {} Hz)", device.name, device.channels, device.sample_rate);
                if ui.selectable_label(device.name == current, label).clicked() && device.name != current {
                    app.settings.input_device = Some(device.name.clone());
                    routing_changed = true;
                }
            }
        });
        ui.end_row();

        ui.label("Input channel");
        let channels =
            app.input_devices.iter().find(|d| d.name == current).map_or(0, |d| d.channels as usize);
        let selected = app.settings.input_channel;
        egui::ComboBox::from_id_salt("input_channel").selected_text(channel_label(selected)).show_ui(
            ui,
            |ui| {
                for channel in 0..channels {
                    if ui.selectable_label(channel == selected, channel_label(channel)).clicked()
                        && channel != selected
                    {
                        app.settings.input_channel = channel;
                        routing_changed = true;
                    }
                }
            },
        );
        ui.end_row();

        ui.label("CV output device");
        let output = app.output_device_name().unwrap_or_default();
        egui::ComboBox::from_id_salt("output_device").selected_text(&output).width(320.0).show_ui(ui, |ui| {
            for device in &app.output_devices {
                let label = format!("{} ({} ch)", device.name, device.channels);
                if ui.selectable_label(device.name == output, label).clicked() && device.name != output {
                    app.settings.output_device = Some(device.name.clone());
                    routing_changed = true;
                }
            }
        });
        ui.end_row();
    });
    ui.horizontal(|ui| {
        if ui.button("Restart audio").clicked() {
            routing_changed = true;
        }
        if ui.button("Rescan devices").clicked() {
            app.rescan_devices();
            if app.active_input.is_none() {
                routing_changed = true;
            }
        }
        match &app.session_rate {
            Some(rate) if *rate == PREFERRED_SAMPLE_RATE => {
                ui.label(RichText::new(format!("{rate} Hz")).color(GREEN));
            }
            Some(rate) => {
                ui.colored_label(AMBER, format!("{rate} Hz: set the UCX to 44.1 kHz in Fireface Settings"));
            }
            None => {}
        }
    });
    ui.label(RichText::new("The \"UCX2 Live\" aggregate is never offered; use the UCX itself (Fireface). Changing devices switches every CV output OFF.").color(DIM));
    if routing_changed {
        app.restart_audio();
    }
}

fn channel_label(channel: usize) -> String {
    match channel {
        2 => "In 3 (Inst/Line 3, Hi-Z)".to_string(),
        3 => "In 4 (Inst/Line 4)".to_string(),
        other => format!("In {}", other + 1),
    }
}
