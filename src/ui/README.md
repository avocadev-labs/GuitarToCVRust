# ui

eframe/egui, dark theme, repaint at ~60 Hz. `app.rs` owns state and the audio session; each tab
is one file (`play.rs`, `tuner.rs`, `cv_outputs.rs`, `monitor.rs`), `widgets.rs` = lamps/meters.
Settings are saved at most once a second when they change, and on quit (after every CV row is set
to 0 V). Keys: Option+1..4 tabs; on Play, Space start/stop, T tap, Up/Down tempo.
