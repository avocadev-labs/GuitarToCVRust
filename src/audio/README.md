# audio

- `devices.rs`: lists CoreAudio devices through cpal, hides "UCX2 Live", auto-picks only a
  "Fireface" device (never some other device on its own).
- `session.rs`: two streams. The input callback slices the chosen channel into 128-frame hops and
  runs `engine::processor`. The output callback renders the newest CV onto playback channels 3..6
  (jack k = channel k); channels 1/2 and everything else are written as zeros. They exchange data
  through `triple_buffer` (config in, `CvState` across, telemetry out). Picks cross as counters,
  so none is lost between callbacks. Device buffers ask for 128 frames when the device allows it.
- `click.rs`: metronome click on the system default output, beat clock inside the callback.

The streams use the device's current sample rate (the UI warns when it is not 44.1 kHz) and never
change device settings.
