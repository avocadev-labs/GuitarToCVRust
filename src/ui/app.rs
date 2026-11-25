//! The eframe app: owns the settings, this session's CV state, the audio session and the
//! metronome, and draws the four tabs.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use eframe::egui::{self, Key, RichText};

use super::cv_outputs::CalibrationEntry;
use super::widgets::{AMBER, DIM, RED};
use super::{cv_outputs, monitor, play, tuner};
use crate::audio::click::Click;
use crate::audio::devices::{self, DeviceInfo, Direction};
use crate::audio::session::{Routing, Session};
use crate::config::{CV_SIGNAL_COUNT, EngineConfig, PLAY_TRAIL_SECONDS};
use crate::engine::shared::{OutputTelemetry, Telemetry};
use crate::model::cv_outputs::CvRuntime;
use crate::model::metronome::{TapTempo, clamp_bpm};
use crate::model::settings::Settings;

const REPAINT_EVERY: Duration = Duration::from_millis(16);
const SAVE_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Play,
    Tuner,
    CvOutputs,
    Monitor,
}

impl Tab {
    fn from_name(name: &str) -> Self {
        TABS.iter().find(|(_, n, _)| *n == name).map_or(Tab::Play, |(tab, _, _)| *tab)
    }

    fn name(self) -> &'static str {
        TABS.iter().find(|(tab, _, _)| *tab == self).map_or("Play", |(_, n, _)| n)
    }
}

const TABS: [(Tab, &str, Key); 4] = [
    (Tab::Play, "Play", Key::Num1),
    (Tab::Tuner, "Tuner", Key::Num2),
    (Tab::CvOutputs, "CV Outputs", Key::Num3),
    (Tab::Monitor, "Monitor", Key::Num4),
];

pub struct GuitarToCvApp {
    pub settings: Settings,
    saved: Settings,
    last_save: Instant,
    pub runtime: CvRuntime,
    session: Option<Session>,
    /// The input device in use; settings.input_device only holds an explicit user choice.
    pub active_input: Option<String>,
    pub session_rate: Option<u32>,
    audio_error: Option<String>,
    pub cv_error: Option<String>,
    pub input_devices: Vec<DeviceInfo>,
    pub output_devices: Vec<DeviceInfo>,
    tab: Tab,
    pub telemetry: Telemetry,
    pub out_telemetry: Option<OutputTelemetry>,
    /// (seconds since start, hz, gate, velocity) for the Play tab's trail.
    pub trail: VecDeque<(f64, f32, bool, f32)>,
    pub click: Option<Click>,
    pub click_error: Option<String>,
    taps: TapTempo,
    pub tuner_lock: Option<usize>,
    pub calibration_entries: [CalibrationEntry; CV_SIGNAL_COUNT],
    sent_config: Option<EngineConfig>,
    started: Instant,
}

impl GuitarToCvApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let settings = Settings::load();
        let mut app = Self {
            saved: settings.clone(),
            tab: Tab::from_name(&settings.tab),
            settings,
            last_save: Instant::now(),
            runtime: CvRuntime::default(),
            session: None,
            active_input: None,
            session_rate: None,
            audio_error: None,
            cv_error: None,
            input_devices: Vec::new(),
            output_devices: Vec::new(),
            telemetry: Telemetry::default(),
            out_telemetry: None,
            trail: VecDeque::new(),
            click: None,
            click_error: None,
            taps: TapTempo::default(),
            tuner_lock: None,
            calibration_entries: Default::default(),
            sent_config: None,
            started: Instant::now(),
        };
        app.rescan_devices();
        app.restart_audio();
        app
    }

    pub fn rescan_devices(&mut self) {
        self.input_devices = devices::list(Direction::Input);
        self.output_devices = devices::list(Direction::Output);
    }

    /// The CV output device: the saved one if present, else the input device when it also has
    /// outputs (the UCX itself), else none.
    pub fn output_device_name(&self) -> Option<String> {
        let names: Vec<String> = self.output_devices.iter().map(|d| d.name.clone()).collect();
        let wanted = self.settings.output_device.as_deref().or(self.active_input.as_deref());
        wanted.filter(|w| names.iter().any(|n| n == w)).map(str::to_string)
    }

    /// (Re)opens the audio with the current routing. Every CV row is switched OFF first.
    pub fn restart_audio(&mut self) {
        self.session = None;
        self.runtime = CvRuntime::default();
        self.sent_config = None;
        let names: Vec<String> = self.input_devices.iter().map(|d| d.name.clone()).collect();
        let Some(index) = devices::choose(&names, self.settings.input_device.as_deref()) else {
            self.active_input = None;
            self.session_rate = None;
            self.audio_error = Some(
                "UCX II (\"Fireface\") not found: connect its USB to this Mac, then Rescan devices on the Monitor tab"
                    .into(),
            );
            return;
        };
        self.active_input = Some(names[index].clone());
        let routing = Routing {
            input_device: names[index].clone(),
            input_channel: self.settings.input_channel,
            output_device: self.output_device_name(),
        };
        match Session::start(&routing, &self.settings.engine_config(&self.runtime)) {
            Ok(session) => {
                self.session_rate = Some(session.sample_rate);
                self.session = Some(session);
                self.audio_error = None;
            }
            Err(error) => {
                self.session_rate = None;
                self.audio_error = Some(error);
            }
        }
    }

    pub fn all_outputs_off(&mut self) {
        self.runtime = CvRuntime::default();
        self.cv_error = None;
    }

    pub fn report_cv(&mut self, result: Result<(), String>) {
        self.cv_error = result.err();
    }

    pub fn toggle_metronome(&mut self) {
        if self.click.take().is_some() {
            return;
        }
        let m = &self.settings.metronome;
        match Click::start(m.bpm, m.per_bar, m.volume) {
            Ok(click) => {
                self.click = Some(click);
                self.click_error = None;
            }
            Err(error) => self.click_error = Some(error),
        }
    }

    pub fn tap(&mut self) {
        if let Some(bpm) = self.taps.tap(self.started.elapsed().as_secs_f64()) {
            self.settings.metronome.bpm = bpm;
        }
    }

    /// Zero-based beat within the bar of the last click, while the metronome runs.
    pub fn current_beat(&self) -> Option<u32> {
        let click = self.click.as_ref()?;
        let beats = click.shared.beats.load(std::sync::atomic::Ordering::Relaxed);
        let per_bar = self.settings.metronome.per_bar.max(1) as u64;
        (beats > 0).then(|| ((beats - 1) % per_bar) as u32)
    }

    fn poll_audio(&mut self) {
        let Some(session) = &mut self.session else { return };
        if session.failed() {
            self.audio_error =
                Some("the audio device stopped (unplugged or reconfigured): Restart audio".into());
        }
        let cfg = self.settings.engine_config(&self.runtime);
        if self.sent_config != Some(cfg) {
            session.set_config(&cfg);
            self.sent_config = Some(cfg);
        }
        self.telemetry = session.telemetry();
        self.out_telemetry = session.output_telemetry();
        let now = self.started.elapsed().as_secs_f64();
        let t = self.telemetry;
        self.trail.push_back((now, t.hz, t.gate, t.velocity));
        while self.trail.front().is_some_and(|p| now - p.0 > PLAY_TRAIL_SECONDS) {
            self.trail.pop_front();
        }
    }

    fn sync_metronome(&self) {
        if let Some(click) = &self.click {
            let m = &self.settings.metronome;
            click.shared.set(m.bpm, m.per_bar, m.volume);
        }
    }

    fn save_when_changed(&mut self) {
        if self.settings != self.saved && self.last_save.elapsed() >= SAVE_EVERY {
            if let Err(error) = self.settings.save() {
                self.audio_error = Some(format!("cannot save settings: {error}"));
            }
            self.saved = self.settings.clone();
            self.last_save = Instant::now();
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (alt, pressed) = ctx.input(|i| {
            let pressed: Vec<Key> = [
                Key::Num1,
                Key::Num2,
                Key::Num3,
                Key::Num4,
                Key::Space,
                Key::T,
                Key::ArrowUp,
                Key::ArrowDown,
            ]
            .into_iter()
            .filter(|k| i.key_pressed(*k))
            .collect();
            (i.modifiers.alt, pressed)
        });
        for key in pressed {
            if alt {
                if let Some((tab, _, _)) = TABS.iter().find(|(_, _, k)| *k == key) {
                    self.tab = *tab;
                }
                continue;
            }
            if self.tab != Tab::Play {
                continue;
            }
            let bpm = &mut self.settings.metronome.bpm;
            match key {
                Key::Space => self.toggle_metronome(),
                Key::T => self.tap(),
                Key::ArrowUp => *bpm = clamp_bpm(*bpm + 1.0),
                Key::ArrowDown => *bpm = clamp_bpm(*bpm - 1.0),
                _ => {}
            }
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, name, _) in TABS {
                ui.selectable_value(&mut self.tab, tab, RichText::new(name).size(17.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let on = self.runtime.enabled.iter().filter(|on| **on).count();
                if on > 0 {
                    ui.label(RichText::new(format!("CV ON: {on}")).color(RED).strong());
                } else {
                    ui.label(RichText::new("CV outputs off").color(DIM));
                }
                let device = self.active_input.clone().unwrap_or_else(|| "no input".into());
                ui.label(
                    RichText::new(format!("{device} · In {}", self.settings.input_channel + 1)).color(DIM),
                );
            });
        });
        if let Some(error) = &self.audio_error {
            ui.colored_label(AMBER, error);
        }
    }
}

impl eframe::App for GuitarToCvApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.keys(ctx);
        self.poll_audio();
        egui::TopBottomPanel::top("tabs").show(ctx, |ui| self.header(ui));
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                Tab::Play => play::show(self, ui),
                Tab::Tuner => tuner::show(self, ui),
                Tab::CvOutputs => cv_outputs::show(self, ui),
                Tab::Monitor => monitor::show(self, ui),
            });
        });
        self.settings.tab = self.tab.name().to_string();
        self.sync_metronome();
        self.save_when_changed();
        ctx.request_repaint_after(REPAINT_EVERY);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Outputs to 0 V before the streams close.
        self.runtime = CvRuntime::default();
        if let Some(session) = &mut self.session {
            session.set_config(&self.settings.engine_config(&self.runtime));
        }
        std::thread::sleep(Duration::from_millis(50));
        if let Err(error) = self.settings.save() {
            eprintln!("cannot save settings: {error}");
        }
    }
}
