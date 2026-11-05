//! Sega Master System preset devices. Work RAM, cartridge, VDP, PSG, and pads.

mod controllers;
mod map;
mod ports;
mod video;

pub use controllers::{Bridge, Pads};
pub use map::Map;
pub use ports::{PadsPort, PsgPort, VdpPort};
pub use video::SmsVideo;

/// Guest CPU clock in hertz (NTSC).
pub const CLOCK_HZ: u32 = 3_579_545;
/// Display refresh rate (NTSC).
pub const FRAME_HZ: u32 = 60;
/// Screen width in pixels.
pub const SCREEN_WIDTH: u16 = 256;
/// Screen height in pixels.
pub const SCREEN_HEIGHT: u16 = 192;
