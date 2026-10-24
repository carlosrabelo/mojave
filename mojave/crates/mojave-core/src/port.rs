//! A guest device on the port bus.
//!
//! A port device is not a memory [`Device`](crate::Device). The machine does not tick it.

/// Port-space device. The bus passes a device-local offset.
///
/// `read_mapped_port` and `write_mapped_port` also receive the full guest port
/// so a decoder can see A8–A15. The defaults use the offset only.
pub trait PortDevice {
    /// Read one byte at a device-local port offset.
    fn read_port(&mut self, address: u16) -> u8;

    /// Write one byte at a device-local port offset.
    fn write_port(&mut self, address: u16, value: u8);

    /// Read using the full guest `port` and the device-local `offset`.
    fn read_mapped_port(&mut self, _port: u16, offset: u16) -> u8 {
        self.read_port(offset)
    }

    /// Write using the full guest `port` and the device-local `offset`.
    fn write_mapped_port(&mut self, _port: u16, offset: u16, value: u8) {
        self.write_port(offset, value);
    }
}
