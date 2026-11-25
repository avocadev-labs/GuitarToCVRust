//! GuitarToCV for the Mac: tracks a guitar or bass on the UCX II's Inst/Line 3 and sends
//! unquantised 1 V/oct pitch, gate/trigger and velocity CV to its DC-coupled outputs 3..6.

pub mod audio;
pub mod config;
pub mod dsp;
pub mod engine;
pub mod model;
pub mod ui;
