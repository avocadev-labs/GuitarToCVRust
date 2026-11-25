//! Small drawing helpers shared by the tabs.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};

pub const GREEN: Color32 = Color32::from_rgb(0x7d, 0xdc, 0x8a);
pub const AMBER: Color32 = Color32::from_rgb(0xf2, 0xb6, 0x55);
pub const RED: Color32 = Color32::from_rgb(0xe8, 0x5d, 0x5d);
pub const DIM: Color32 = Color32::from_rgb(0x85, 0x8e, 0x99);
pub const TRACK: Color32 = Color32::from_rgb(0x26, 0x2b, 0x32);

/// A round on/off lamp with a label.
pub fn lamp(ui: &mut egui::Ui, on: bool, color: Color32, label: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 6.0, if on { color } else { TRACK });
        ui.label(label);
    });
}

/// A horizontal level bar from `min` to `max` with an optional marker line.
/// @param value   current value (dB or volts)
/// @param marker  a threshold to draw, if any
pub fn level_bar(ui: &mut egui::Ui, value: f32, min: f32, max: f32, marker: Option<f32>, color: Color32) {
    let width = ui.available_width().min(520.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 3.0, TRACK);
    let fraction = |v: f32| ((v - min) / (max - min)).clamp(0.0, 1.0);
    let filled = Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction(value), rect.height()));
    painter.rect_filled(filled, 3.0, color);
    if let Some(mark) = marker {
        let x = rect.left() + rect.width() * fraction(mark);
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(2.0_f32, AMBER),
        );
    }
}

/// A horizontal cents meter (-range..range) with a moving needle line and an in-tune zone.
pub fn cents_meter(ui: &mut egui::Ui, cents: Option<f32>, range: f32, in_tune: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 64.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 6.0, TRACK);
    let x_of = |c: f32| rect.center().x + rect.width() * 0.5 * (c / range).clamp(-1.0, 1.0);
    let zone = Rect::from_x_y_ranges(x_of(-in_tune)..=x_of(in_tune), rect.y_range());
    painter.rect_filled(zone, 0.0, Color32::from_rgba_unmultiplied(0x7d, 0xdc, 0x8a, 40));
    let mut tick = -range;
    while tick <= range + 0.01 {
        let major = (tick.rem_euclid(25.0)).abs() < 0.01;
        let height = if major { 18.0 } else { 9.0 };
        let x = x_of(tick);
        painter.line_segment(
            [Pos2::new(x, rect.bottom() - height), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, DIM),
        );
        tick += 5.0;
    }
    if let Some(c) = cents {
        let color = if c.abs() <= in_tune { GREEN } else { AMBER };
        let x = x_of(c);
        painter.line_segment(
            [Pos2::new(x, rect.top() + 4.0), Pos2::new(x, rect.bottom() - 4.0)],
            Stroke::new(5.0_f32, color),
        );
    }
}
