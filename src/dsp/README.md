# dsp

Line-by-line port of the Pi engine's `engine/` (C++17). Same constants, same algorithm order, so
results match: the synthetic tests give the same numbers to 0.001 cent and the same latencies.

| File | Pi source | Role |
|---|---|---|
| `frontend.rs` | `frontend.*` | DC block, 4th-order Butterworth low-pass, decimation, history |
| `nsdf.rs` | `pitch/nsdf.*`, `pitch/detector.h` | MPM full search + restricted near search with sub-octave check |
| `tracker.rs` | `tracker.*` | envelope, onset, lock/confirm, octave guard, dropout hold, smoothing, gate, velocity |
| `cv.rs` | `cv.h` | tracker state → volts (1 V/oct above ref_hz) |
| `articulation.rs` | `articulation.*` | Analog Synth mode: level-held gate, mute detect, re-pick retrigger, tail guard |
| `cv_render.rs` | `cv_output.*` (`CvRenderer`) | per-sample CV for jacks 3..6, DFAM pulse / synth gate, calibration, tests |
| `fundamental.rs` | `fundamental.*` | tuner reading: first partial via Hann DTFT peak |

Not ported: YIN/ACF/ZCR (benchmark only), the bass voice (rejected by the user), MIDI keyboard,
UDP telemetry, `DacCalibration` (no external DAC on the Mac).

Everything allocates only in `new()`; `Tracker::reset()` is allocation-free.
