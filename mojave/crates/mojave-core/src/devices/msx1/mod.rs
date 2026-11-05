//! MSX1 preset devices. Slots, PPI, and the CPU map.

mod map;
mod ports;

pub use map::Map;
pub use ports::PpiPort;

/// Guest CPU clock in hertz.
pub const CLOCK_HZ: u32 = 3_579_545;
/// Display refresh rate.
pub const FRAME_HZ: u32 = 60;
/// Screen width in pixels.
pub const SCREEN_WIDTH: u16 = 256;
/// Screen height in pixels.
pub const SCREEN_HEIGHT: u16 = 192;
