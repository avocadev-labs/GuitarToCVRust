# model

GUI-independent state and rules, all covered by `tests/`:
`settings.rs` (saved JSON; enabled rows are never saved), `cv_outputs.rs` (per-mode jack presets
DFAM 3/5/4 and Synth 3/6/4, no jack 1/2, no two enabled rows on one jack, tests only on enabled
rows), `calibration.rs` (one-point from the 1 V test, two-point with 0 V), `tuner.rs`, `notes.rs`
(display only), `metronome.rs` (tap tempo).
