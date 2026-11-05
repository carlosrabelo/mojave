//! Commodore 64 preset devices. The PLA map owns the 6510 port and bank windows.

mod d64;
mod keyboard;
mod map;
mod video;

pub use d64::{SECTOR_SIZE, read_sector, sector_offset};
pub use keyboard::{Bridge, KeyMatrix};
pub use map::Map;
pub use video::VicVideo;

/// PAL guest clock from the constitution.
pub const CLOCK_HZ: u32 = 985_248;
/// Display refresh rate.
pub const FRAME_HZ: u32 = 50;
/// Guest cycles in one frame at [`FRAME_HZ`].
pub const CYCLES_PER_FRAME: u32 = CLOCK_HZ / FRAME_HZ;
/// Default VIC-II display window (40×25 cells).
pub const SCREEN_WIDTH: u16 = 320;
pub const SCREEN_HEIGHT: u16 = 200;
