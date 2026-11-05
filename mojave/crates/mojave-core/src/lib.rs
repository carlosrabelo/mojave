//! Guest devices, bus, CPUs, and machines.
//!
//! This crate performs no host I/O.

pub mod bus;
pub mod cartridge;
pub mod cassette;
pub mod cpu;
pub mod device;
pub mod devices;
pub mod diskette;
pub mod framebuffer;
pub mod keyboard;
pub mod m6502;
pub mod m6507;
pub mod machine;
pub mod machines;
pub mod memory;
pub mod port;
pub mod screen;
pub mod tty;
pub mod z80;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use bus::{Bus, Overlap};
pub use cartridge::{Cartridge, CartridgeMap};
pub use cassette::Cassette;
pub use cpu::{Cpu, Register, SharedBus};
pub use device::Device;
pub use diskette::Diskette;
pub use framebuffer::{DirtyRect, Framebuffer};
pub use keyboard::{HostKey, Keyboard};
pub use m6502::M6502;
pub use m6507::M6507;
pub use machine::Machine;
pub use memory::Memory;
pub use port::PortDevice;
pub use screen::{ScreenRegistry, SharedFramebuffer, Video};
pub use tty::Tty;
pub use z80::Z80;

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_member_runs_tests() {}
}
