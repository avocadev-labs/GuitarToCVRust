//! A running audio session: the input stream runs the engine once per hop, the output stream
//! renders the CV onto jacks 3..6 of the output device. The two callbacks and the GUI meet only
//! in lock-free triple buffers; neither callback allocates, locks or panics.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{
    BufferSize, SampleFormat, SampleRate, Stream, StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};
use triple_buffer::{Input, Output, TripleBuffer};

use super::devices::{Direction, find};
use crate::config::{CV_FIRST_JACK, CV_JACK_COUNT, EngineConfig, HOP, MAX_RENDER_FRAMES};
use crate::dsp::cv_render::CvRenderer;
use crate::dsp::tracker::to_db;
use crate::engine::processor::Processor;
use crate::engine::shared::{CvState, OutputTelemetry, Telemetry};

/// Where the session reads and writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routing {
    pub input_device: String,
    /// Zero-based input channel (2 = Inst/Line 3).
    pub input_channel: usize,
    /// None = no CV output stream (input only).
    pub output_device: Option<String>,
}

pub struct Session {
    _input: Stream,
    _output: Option<Stream>,
    engine_cfg: Input<EngineConfig>,
    render_cfg: Option<Input<EngineConfig>>,
    telemetry: Output<Telemetry>,
    output_telemetry: Option<Output<OutputTelemetry>>,
    failed: Arc<AtomicBool>,
    pub sample_rate: u32,
    pub output_channels: usize,
}

/// Small device buffers keep the CV close to the hop; the device default when HOP is refused.
/// @return the stream config, or a message when the device does not deliver 32-bit float
fn stream_config(supported: &SupportedStreamConfig) -> Result<StreamConfig, String> {
    if supported.sample_format() != SampleFormat::F32 {
        return Err(format!("the device delivers {:?}, not 32-bit float", supported.sample_format()));
    }
    let wanted = HOP as u32;
    let buffer_size = match supported.buffer_size() {
        SupportedBufferSize::Range { min, max } if (*min..=*max).contains(&wanted) => {
            BufferSize::Fixed(wanted)
        }
        _ => BufferSize::Default,
    };
    Ok(StreamConfig {
        channels: supported.channels(),
        sample_rate: SampleRate(supported.sample_rate().0),
        buffer_size,
    })
}

impl Session {
    /// Opens and starts the streams.
    /// @param routing  devices and channel
    /// @param initial  the configuration to start with (every CV row off)
    /// @return the running session, or a message for the user
    pub fn start(routing: &Routing, initial: &EngineConfig) -> Result<Self, String> {
        let failed = Arc::new(AtomicBool::new(false));
        let device = find(Direction::Input, &routing.input_device)
            .ok_or_else(|| format!("input device \"{}\" not found", routing.input_device))?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let channels = supported.channels();
        let rate = supported.sample_rate().0;
        if routing.input_channel >= channels as usize {
            return Err(format!("the input device has only {channels} channels"));
        }
        let cfg = EngineConfig { sample_rate: rate as f64, ..*initial };

        let (engine_cfg, mut engine_cfg_out) = TripleBuffer::new(&cfg).split();
        let (mut telemetry_in, telemetry) = TripleBuffer::new(&Telemetry::default()).split();
        let (mut cv_in, cv_out) = TripleBuffer::new(&CvState::default()).split();

        let mut processor = Processor::new(rate as f64);
        let mut block = [0.0f32; HOP];
        let mut filled = 0usize;
        let mut peak = 0.0f32;
        let mut snapshot = Telemetry { sample_rate: rate as f64, ..Telemetry::default() };
        let mut cv_state = CvState::default();
        let stride = channels as usize;
        let channel = routing.input_channel;
        let on_input = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            for frame in data.chunks_exact(stride) {
                let sample = frame[channel];
                peak = peak.max(sample.abs());
                block[filled] = sample;
                filled += 1;
                if filled < HOP {
                    continue;
                }
                filled = 0;
                let live = engine_cfg_out.read();
                let hop = processor.process(live, &block);
                cv_state.frame = hop.cv;
                cv_state.trigger_seq += hop.cv.trigger as u64;
                cv_state.retrigger_seq += hop.cv.retrigger as u64;
                cv_in.write(cv_state);
                snapshot.hops += 1;
                snapshot.instrument = live.instrument;
                snapshot.hz = hop.out.hz;
                snapshot.raw_hz = hop.out.raw_hz;
                snapshot.clarity = hop.out.clarity;
                snapshot.gate = hop.out.gate;
                snapshot.onsets += hop.out.onset as u64;
                snapshot.env_db = hop.out.env_db;
                snapshot.input_peak_db = to_db(peak);
                snapshot.velocity = hop.out.velocity;
                snapshot.fundamental_hz = hop.fundamental_hz;
                snapshot.latency_ms = hop.out.analysis_latency_ms;
                snapshot.cv_pitch_volts = hop.cv.pitch_volts;
                snapshot.cv_gate_volts = hop.cv.gate_volts;
                snapshot.cv_velocity_volts = hop.cv.velocity_volts;
                snapshot.retriggers += hop.cv.retrigger as u64;
                snapshot.process_micros = hop.process_micros;
                snapshot.process_micros_max = snapshot.process_micros_max.max(hop.process_micros);
                telemetry_in.write(snapshot);
                peak = 0.0;
            }
        };
        let input_failed = failed.clone();
        let on_error = move |_: cpal::StreamError| input_failed.store(true, Ordering::Relaxed);
        let input = device
            .build_input_stream(&stream_config(&supported)?, on_input, on_error, None)
            .map_err(|e| format!("cannot open the input (microphone permission?): {e}"))?;
        input.play().map_err(|e| format!("cannot start the input: {e}"))?;

        let mut session = Self {
            _input: input,
            _output: None,
            engine_cfg,
            render_cfg: None,
            telemetry,
            output_telemetry: None,
            failed,
            sample_rate: rate,
            output_channels: 0,
        };
        if let Some(name) = &routing.output_device {
            session.start_output(name, &cfg, cv_out)?;
        }
        Ok(session)
    }

    fn start_output(
        &mut self,
        name: &str,
        cfg: &EngineConfig,
        mut cv_out: Output<CvState>,
    ) -> Result<(), String> {
        let device =
            find(Direction::Output, name).ok_or_else(|| format!("output device \"{name}\" not found"))?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let channels = supported.channels();
        let rate = supported.sample_rate().0;
        let (render_cfg, mut render_cfg_out) = TripleBuffer::new(cfg).split();
        let (mut out_telemetry_in, out_telemetry) = TripleBuffer::new(&OutputTelemetry::default()).split();

        let mut renderer = CvRenderer::default();
        let mut scratch = [0.0f32; MAX_RENDER_FRAMES * CV_JACK_COUNT];
        let mut seen = CvState::default();
        let mut sent =
            OutputTelemetry { channels: channels as usize, sample_rate: rate, ..Default::default() };
        let stride = channels as usize;
        // Jack k is playback channel k (1-based): jacks 3..6 = channels 2..5. Channels 0/1 (the
        // monitors) and everything past jack 6 stay silent.
        let first = CV_FIRST_JACK - 1;
        let usable = stride.saturating_sub(first).min(CV_JACK_COUNT);
        let on_output = move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            data.fill(0.0);
            let mut live = *render_cfg_out.read();
            live.sample_rate = rate as f64;
            let latest = *cv_out.read();
            let mut frame = latest.frame;
            frame.trigger = latest.trigger_seq != seen.trigger_seq;
            frame.retrigger = latest.retrigger_seq != seen.retrigger_seq;
            seen = latest;
            for chunk in data.chunks_mut(MAX_RENDER_FRAMES * stride) {
                let frames = chunk.len() / stride;
                let cv = &mut scratch[..frames * CV_JACK_COUNT];
                renderer.render(&live, &frame, cv);
                frame.trigger = false;
                frame.retrigger = false;
                for (out, cv) in chunk.chunks_exact_mut(stride).zip(cv.as_chunks::<CV_JACK_COUNT>().0) {
                    out[first..first + usable].copy_from_slice(&cv[..usable]);
                }
            }
            sent.volts = renderer.last_volts();
            sent.callbacks += 1;
            out_telemetry_in.write(sent);
        };
        let output_failed = self.failed.clone();
        let on_error = move |_: cpal::StreamError| output_failed.store(true, Ordering::Relaxed);
        let output = device
            .build_output_stream(&stream_config(&supported)?, on_output, on_error, None)
            .map_err(|e| format!("cannot open the CV output: {e}"))?;
        output.play().map_err(|e| format!("cannot start the CV output: {e}"))?;
        self._output = Some(output);
        self.render_cfg = Some(render_cfg);
        self.output_telemetry = Some(out_telemetry);
        self.output_channels = stride;
        Ok(())
    }

    /// Hands a new live configuration to both audio threads.
    pub fn set_config(&mut self, cfg: &EngineConfig) {
        let cfg = EngineConfig { sample_rate: self.sample_rate as f64, ..*cfg };
        self.engine_cfg.write(cfg);
        if let Some(render) = &mut self.render_cfg {
            render.write(cfg);
        }
    }

    pub fn telemetry(&mut self) -> Telemetry {
        *self.telemetry.read()
    }

    pub fn output_telemetry(&mut self) -> Option<OutputTelemetry> {
        self.output_telemetry.as_mut().map(|t| *t.read())
    }

    /// @return true once a stream reported an error (device unplugged, format change)
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}
