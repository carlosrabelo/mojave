//! A guest device on the port bus.
//!
//! A port device is not a memory [`Device`](crate::Device). The machine does not tick it.

/// Port-space device. The bus passes a device-local offset.
pub trait PortDevice {
    /// Read one byte at a device-local port offset.
    fn read_port(&mut self, address: u16) -> u8;

    /// Write one byte at a device-local port offset.
    fn write_port(&mut self, address: u16, value: u8);
}
