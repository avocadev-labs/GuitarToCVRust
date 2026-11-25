//! Multimeter calibration of one CV row. The engine sends `sample = (V - offset) / scale`; the
//! readings taken while a test voltage is sent pin down the row's real straight line.

use crate::config::{FULL_SCALE_RANGE_VOLTS, OFFSET_RANGE_VOLTS};

/// A row's calibration: volts per unit sample value, and volts at sample value 0.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Calibration {
    pub scale: f32,
    pub offset: f32,
}

fn sample_for(volts: f32, cal: Calibration) -> f32 {
    (volts - cal.offset) / cal.scale
}

fn checked(scale: f32, offset: f32) -> Result<Calibration, String> {
    if !(FULL_SCALE_RANGE_VOLTS.0..=FULL_SCALE_RANGE_VOLTS.1).contains(&scale) {
        return Err(format!("the reading gives a full scale of {scale:.2} V; check the probes and the test"));
    }
    if !(OFFSET_RANGE_VOLTS.0..=OFFSET_RANGE_VOLTS.1).contains(&offset) {
        return Err(format!("the reading gives an offset of {offset:.3} V; check the probes and the test"));
    }
    Ok(Calibration { scale, offset })
}

/// One-point calibration from the 1.000 V test: corrects the scale, keeps the offset.
/// @param cal          the calibration the reading was taken with
/// @param test_volts   the voltage that was sent (1.0)
/// @param measured     volts the multimeter showed
/// @return the calibration that makes the next test read exactly `test_volts`
pub fn from_one_reading(cal: Calibration, test_volts: f32, measured: f32) -> Result<Calibration, String> {
    let sample = sample_for(test_volts, cal);
    if sample.abs() < 1e-6 {
        return Err("the test voltage equals the offset; send 1.000 V".into());
    }
    checked((measured - cal.offset) / sample, cal.offset)
}

/// Two-point calibration from the 0 V and 1 V tests (fixes scale and offset).
/// @param cal       the calibration both readings were taken with
/// @param at_0v     volts read while the 0 V test was on
/// @param at_1v     volts read while the 1 V test was on
pub fn from_two_readings(cal: Calibration, at_0v: f32, at_1v: f32) -> Result<Calibration, String> {
    let (s0, s1) = (sample_for(0.0, cal), sample_for(1.0, cal));
    let scale = (at_1v - at_0v) / (s1 - s0);
    checked(scale, at_0v - scale * s0)
}
