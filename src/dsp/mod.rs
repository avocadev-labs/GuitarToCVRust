//! Signal processing, ported from the Pi engine. Nothing here does I/O, allocates after
//! construction, or blocks: every type is safe to drive from the audio thread.

pub mod articulation;
pub mod cv;
pub mod cv_render;
pub mod frontend;
pub mod fundamental;
pub mod nsdf;
pub mod tracker;
