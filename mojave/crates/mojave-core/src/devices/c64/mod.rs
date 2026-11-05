//! Commodore 64 preset devices. The PLA map owns the 6510 port and bank windows.

mod map;

pub use map::Map;

/// PAL guest clock from the constitution.
pub const CLOCK_HZ: u32 = 985_248;
