//! ZX Spectrum devices. The ULA and port decode stay here.

/// Guest CPU clock in hertz.
pub const CLOCK_HZ: u32 = 3_500_000;
/// Display refresh rate.
pub const FRAME_HZ: u32 = 50;
/// Guest cycles in one frame at [`FRAME_HZ`].
pub const CYCLES_PER_FRAME: u32 = CLOCK_HZ / FRAME_HZ;
