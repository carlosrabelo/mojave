//! Idle expansion ports `0xE8`–`0xEF`. Writes are stored. Reads return `0xFF`.

use crate::PortDevice;

const PORTS: usize = 8;

/// Printer and serial block with no transport attached.
#[derive(Debug)]
pub struct ExpansionPorts {
    stored: [u8; PORTS],
}

impl ExpansionPorts {
    /// Every port idle.
    pub fn new() -> Self {
        Self { stored: [0; PORTS] }
    }

    /// Last byte written to that port offset, when the offset is in range.
    #[cfg(test)]
    pub fn stored(&self, offset: u16) -> Option<u8> {
        self.stored.get(usize::from(offset)).copied()
    }
}

impl Default for ExpansionPorts {
    fn default() -> Self {
        Self::new()
    }
}

impl PortDevice for ExpansionPorts {
    fn read_port(&mut self, _address: u16) -> u8 {
        0xFF
    }

    fn write_port(&mut self, address: u16, value: u8) {
        if let Some(slot) = self.stored.get_mut(usize::from(address)) {
            *slot = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::PortDevice;

    use super::ExpansionPorts;

    #[test]
    fn a_write_is_stored_and_a_read_returns_ff() {
        let mut ports = ExpansionPorts::new();
        assert_eq!(ports.read_port(0), 0xFF);
        ports.write_port(0, 0x41);
        assert_eq!(ports.stored(0), Some(0x41));
        assert_eq!(ports.read_port(0), 0xFF);
        ports.write_port(7, 0x22);
        assert_eq!(ports.stored(7), Some(0x22));
        ports.write_port(8, 0x99);
        assert_eq!(ports.stored(8), None);
    }
}
