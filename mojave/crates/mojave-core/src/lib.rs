//! Guest devices, bus, CPUs, and machines.
//!
//! This crate performs no host I/O.

pub mod bus;
pub mod device;
pub mod memory;

pub use bus::{Bus, Overlap};
pub use device::Device;
pub use memory::Memory;

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_member_runs_tests() {}
}
