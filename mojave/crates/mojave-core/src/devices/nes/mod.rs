//! NES preset devices. Work RAM, mapper 0, PPU/APU wiring, pads, and the cartridge.

mod controllers;
mod map;
mod video;

pub use controllers::{Bridge, Pads};
pub use map::Map;
pub use video::NesVideo;

/// Guest CPU clock in hertz (NTSC).
pub const CLOCK_HZ: u32 = 1_789_773;
/// Display refresh rate (NTSC).
pub const FRAME_HZ: u32 = 60;
/// Screen width in pixels.
pub const SCREEN_WIDTH: u16 = 256;
/// Screen height in pixels.
pub const SCREEN_HEIGHT: u16 = 240;
