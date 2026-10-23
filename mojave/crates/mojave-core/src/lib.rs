//! Guest devices, bus, CPUs, and machines.
//!
//! This crate performs no host I/O.

pub mod device;

pub use device::Device;

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_member_runs_tests() {}
}
