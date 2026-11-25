//! CoreAudio device discovery and the device-choice rules: the UCX II itself ("Fireface") is
//! preferred, and the "UCX2 Live" aggregate is never offered.

use cpal::traits::{DeviceTrait, HostTrait};

use crate::config::{FORBIDDEN_DEVICE, PREFERRED_DEVICE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
}

/// A device as the GUI lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub channels: u16,
    pub sample_rate: u32,
}

/// @return true for a device name the app may use
pub fn allowed(name: &str) -> bool {
    !name.to_lowercase().contains(&FORBIDDEN_DEVICE.to_lowercase())
}

/// Picks the device to use from a list of names.
/// @param names  allowed device names, in system order
/// @param saved  the user's earlier choice, if any
/// @return index of the saved device when present, else the first "Fireface", else None (the
///         app never opens some other device on its own)
pub fn choose(names: &[String], saved: Option<&str>) -> Option<usize> {
    saved
        .and_then(|wanted| names.iter().position(|n| n == wanted))
        .or_else(|| names.iter().position(|n| n.contains(PREFERRED_DEVICE)))
}

/// Lists the allowed devices for one direction, with their current format.
pub fn list(direction: Direction) -> Vec<DeviceInfo> {
    let host = cpal::default_host();
    let devices = match direction {
        Direction::Input => host.input_devices(),
        Direction::Output => host.output_devices(),
    };
    let Ok(devices) = devices else { return Vec::new() };
    devices
        .filter_map(|device| {
            let name = device.name().ok()?;
            let config = match direction {
                Direction::Input => device.default_input_config(),
                Direction::Output => device.default_output_config(),
            }
            .ok()?;
            allowed(&name).then_some(DeviceInfo {
                name,
                channels: config.channels(),
                sample_rate: config.sample_rate().0,
            })
        })
        .collect()
}

/// Finds a device by exact name.
pub fn find(direction: Direction, name: &str) -> Option<cpal::Device> {
    if !allowed(name) {
        return None;
    }
    let host = cpal::default_host();
    let mut devices = match direction {
        Direction::Input => host.input_devices().ok()?,
        Direction::Output => host.output_devices().ok()?,
    };
    devices.find(|d| d.name().is_ok_and(|n| n == name))
}
