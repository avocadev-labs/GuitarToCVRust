# GuitarToCV (Mac, Rust)

Standalone macOS app: tracks a guitar or bass on the RME Fireface UCX II's **Inst/Line 3**
(CoreAudio device "Fireface", 44.1 kHz) and sends **unquantised** 1 V/oct pitch, gate/trigger and
velocity CV to the UCX's DC-coupled line outputs **AN3..AN6**. A port of the C++ Pi engine in
`~/github/GuitarToCV` (branch `worktree-pitch-engine`, read-only reference).

Hard rules: **no pitch quantisation or correction, ever** (note names are display only). **No
audible synth voice** (only the metronome click makes sound). **Every CV output starts OFF**,
outputs 1/2 (monitors) are never CV. **Never** use the "UCX2 Live" aggregate. Never write UCX
registers or change TotalMix: TotalMix owns the mixer (Playback 3..6 must reach AN3..AN6 at 0 dB).

## Commands

| Task | Command |
|---|---|
| Format check / format | `cargo fmt --check` / `cargo fmt` |
| Lint (warnings are errors) | `cargo clippy --all-targets -- -D warnings 2>&1 \| tail -n 40` |
| Tests (quiet summary) | `cargo test --release 2>&1 \| grep -E 'test result\|FAILED\|panicked'` |
| Tests with measured numbers | `cargo test --release -- --nocapture 2>&1 \| grep -E '^  '` |
| Hardware smoke test (opt-in) | `G2CV_INPUT=Fireface G2CV_CHANNEL=2 cargo test --release --test hardware_smoke -- --ignored --nocapture` |
| Build the .app | `scripts/bundle.sh` → `build/GuitarToCV.app` |
| Install + sign + reopen | `scripts/install.sh` → `/Applications/Avocado/Hardware Companions/GuitarToCV.app`, signed "Avocado Local Signing" |

## Structure

- `src/main.rs`: window setup only.
- `src/config.rs`: every constant and default, `EngineConfig`, the live-parameter table.
- `src/dsp/`: the port of the Pi engine (front end, NSDF/MPM, tracker, articulation, CV render,
  tuner meter). Real-time safe. See `src/dsp/README.md`.
- `src/engine/`: per-hop chain (`processor.rs`) and the snapshots shared with the GUI.
- `src/audio/`: cpal/CoreAudio devices, the input + CV-output session, metronome click. See its README.
- `src/model/`: settings (JSON in `~/Library/Application Support/GuitarToCV/`), CV Outputs rules,
  calibration math, tuner modes, note names, tap tempo.
- `src/ui/`: eframe/egui tabs Play, Tuner, CV Outputs, Monitor (Option+1..4).
- `tests/`: one file per unit; `tests/common/` = synthetic plucked strings (stand-in, not a guitar).

## Conventions

- Audio callbacks: no allocation, no locks, no `unwrap`/panics. GUI ↔ audio only through
  `triple_buffer` snapshots and atomics. Both trackers (guitar/bass) are built up front.
- One source of truth: `config::PARAMS` holds live-parameter ranges for validation and sliders.
- Synthetic results are not guitar results; record what was and was not tested on hardware.
- After every change: `scripts/install.sh` (installs, re-signs, reopens).
