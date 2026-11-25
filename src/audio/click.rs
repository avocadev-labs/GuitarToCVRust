//! Metronome click on the system default output (the only sound the app makes; never a synth
//! voice). The beat clock runs in the output callback, so clicks are sample-accurate; the GUI
//! reads the beat counter to light its beat lamps.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use cpal::Stream;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::config::{CLICK_ACCENT_HZ, CLICK_BEAT_HZ, CLICK_SECONDS};

/// Values the GUI changes while the click runs, and the beat count it reads back.
#[derive(Default)]
pub struct ClickShared {
    bpm_bits: AtomicU32,
    per_bar: AtomicU32,
    volume_bits: AtomicU32,
    /// Beats clicked since start (the first beat is beat 1).
    pub beats: AtomicU64,
}

impl ClickShared {
    pub fn set(&self, bpm: f32, per_bar: u32, volume: f32) {
        self.bpm_bits.store(bpm.to_bits(), Ordering::Relaxed);
        self.per_bar.store(per_bar.max(1), Ordering::Relaxed);
        self.volume_bits.store(volume.to_bits(), Ordering::Relaxed);
    }
}

pub struct Click {
    _stream: Stream,
    pub shared: Arc<ClickShared>,
}

impl Click {
    /// Starts clicking at once (beat 1 = the downbeat).
    pub fn start(bpm: f32, per_bar: u32, volume: f32) -> Result<Self, String> {
        let device = cpal::default_host().default_output_device().ok_or("no default output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let rate = config.sample_rate().0 as f32;
        let stride = config.channels() as usize;
        let shared = Arc::new(ClickShared::default());
        shared.set(bpm, per_bar, volume);
        let state = shared.clone();
        let click_len = (CLICK_SECONDS * rate) as u32;
        let mut until_beat = 0.0f32;
        let mut click_left = 0u32;
        let mut phase = 0.0f32;
        let mut step = 0.0f32;
        let on_output = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            let bpm = f32::from_bits(state.bpm_bits.load(Ordering::Relaxed));
            let per_bar = state.per_bar.load(Ordering::Relaxed) as u64;
            let volume = f32::from_bits(state.volume_bits.load(Ordering::Relaxed));
            let beat_samples = rate * 60.0 / bpm.max(1.0);
            for frame in data.chunks_exact_mut(stride) {
                if until_beat <= 0.0 {
                    until_beat += beat_samples;
                    let beat = state.beats.fetch_add(1, Ordering::Relaxed);
                    let hz = if beat % per_bar == 0 { CLICK_ACCENT_HZ } else { CLICK_BEAT_HZ };
                    step = std::f32::consts::TAU * hz / rate;
                    phase = 0.0;
                    click_left = click_len;
                }
                until_beat -= 1.0;
                let mut value = 0.0;
                if click_left > 0 {
                    let envelope = click_left as f32 / click_len as f32;
                    value = volume * envelope * envelope * phase.sin();
                    phase += step;
                    click_left -= 1;
                }
                for (i, out) in frame.iter_mut().enumerate() {
                    *out = if i < 2 { value } else { 0.0 };
                }
            }
        };
        let stream = device
            .build_output_stream(&config.config(), on_output, |_| {}, None)
            .map_err(|e| format!("cannot open the click output: {e}"))?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream, shared })
    }
}
