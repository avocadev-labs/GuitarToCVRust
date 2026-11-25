//! Note names and cents for display only. Nothing here ever touches the CV: the pitch CV is
//! never quantised or corrected.

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// @return the frequency of a MIDI note (A4 = 69 = 440 Hz)
pub fn midi_hz(midi: i32) -> f32 {
    440.0 * ((midi - 69) as f32 / 12.0).exp2()
}

/// @return e.g. "E2" for MIDI 40
pub fn note_name(midi: i32) -> String {
    format!("{}{}", NAMES[midi.rem_euclid(12) as usize], midi.div_euclid(12) - 1)
}

/// @return cents of `hz` above `reference_hz`
pub fn cents_between(hz: f32, reference_hz: f32) -> f32 {
    1200.0 * (hz / reference_hz).log2()
}

/// The nearest equal-tempered note and how far the pitch is from it.
/// @return (midi note, cents off in -50..50), or None for no pitch
pub fn nearest_note(hz: f32) -> Option<(i32, f32)> {
    if hz <= 0.0 || !hz.is_finite() {
        return None;
    }
    let midi = (69.0 + 12.0 * (hz / 440.0).log2()).round() as i32;
    Some((midi, cents_between(hz, midi_hz(midi))))
}
