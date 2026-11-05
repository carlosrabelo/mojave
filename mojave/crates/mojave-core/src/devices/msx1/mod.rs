//! MSX1 preset devices. Slots, PPI, TMS9918A, AY, keyboard, and tape.

mod keyboard;
mod map;
mod ports;
mod video;

pub use keyboard::{Bridge, KeyMatrix};
pub use map::Map;
pub use ports::{AyPort, PpiPort, VdpPort};
pub use video::MsxVideo;

/// Guest CPU clock in hertz.
pub const CLOCK_HZ: u32 = 3_579_545;
/// Display refresh rate.
pub const FRAME_HZ: u32 = 60;
/// Screen width in pixels.
pub const SCREEN_WIDTH: u16 = 256;
/// Screen height in pixels.
pub const SCREEN_HEIGHT: u16 = 192;
