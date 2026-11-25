//! Everything the app remembers between runs, saved as JSON in
//! ~/Library/Application Support/GuitarToCV/settings.json. Enabled CV rows are not part of it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::cv_outputs::{CvRuntime, CvSettings, apply};
use super::tuner::TunerMode;
use crate::config::{DEFAULT_INPUT_CHANNEL, EngineConfig};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MetronomeSettings {
    pub bpm: f32,
    pub per_bar: u32,
    pub volume: f32,
}

impl Default for MetronomeSettings {
    fn default() -> Self {
        Self { bpm: 120.0, per_bar: 4, volume: 0.6 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The tab shown at launch: the one open when the app last quit.
    pub tab: String,
    pub input_device: Option<String>,
    pub input_channel: usize,
    /// None = follow the input device.
    pub output_device: Option<String>,
    pub tuner_mode: TunerMode,
    pub gate_on_db: f32,
    pub cv: CvSettings,
    pub metronome: MetronomeSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            tab: String::new(),
            input_device: None,
            input_channel: DEFAULT_INPUT_CHANNEL,
            output_device: None,
            tuner_mode: TunerMode::default(),
            gate_on_db: EngineConfig::default().gate_on_db,
            cv: CvSettings::default(),
            metronome: MetronomeSettings::default(),
        }
    }
}

impl Settings {
    /// The engine configuration these settings and this session's CV state describe.
    pub fn engine_config(&self, runtime: &CvRuntime) -> EngineConfig {
        let mut cfg = EngineConfig { gate_on_db: self.gate_on_db, ..EngineConfig::default() };
        cfg.apply_instrument(self.tuner_mode.instrument());
        apply(&self.cv, runtime, &mut cfg);
        cfg
    }

    /// Parses saved settings; anything unreadable falls back to the defaults.
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn path() -> Option<PathBuf> {
        let home = std::env::var_os("HOME")?;
        Some(PathBuf::from(home).join("Library/Application Support/GuitarToCV/settings.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Self::from_json(&t))
            .unwrap_or_default()
    }

    /// @return Err with a message when the file cannot be written
    pub fn save(&self) -> Result<(), String> {
        let path = Self::path().ok_or("HOME is not set")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, self.to_json()).map_err(|e| e.to_string())
    }
}
