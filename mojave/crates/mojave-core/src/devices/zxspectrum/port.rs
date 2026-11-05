//! Port `0xFE`: keyboard rows and border colour. Cassette lands in a later task.

use crate::devices::sinclair::KeyMatrix;
use crate::{Device, PortDevice};

use super::Ula;

/// Port `0xFE`. Bits 0–4 are the matrix. Bit 6 is EAR (idle high until tape). Bits 5
/// and 7 read as 1. A write stores the border colour.
#[derive(Clone)]
pub struct PortFe {
    keys: KeyMatrix,
    ula: Ula,
}

impl PortFe {
    /// Shared matrix and ULA border latch. EAR reads idle high.
    pub fn new(keys: KeyMatrix, ula: Ula) -> Self {
        Self { keys, ula }
    }

    fn scan(&self, high: u8) -> u8 {
        let keys = (!self.keys.pressed(high)) & 0x1F;
        // Idle EAR high on bit 6. Bits 5 and 7 stay 1.
        keys | 0xE0
    }
}

impl PortDevice for PortFe {
    fn read_port(&mut self, _address: u16) -> u8 {
        self.scan(0xFF)
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.ula.set_border(value);
    }

    fn read_mapped_port(&mut self, port: u16, _offset: u16) -> u8 {
        self.scan((port >> 8) as u8)
    }

    fn write_mapped_port(&mut self, _port: u16, _offset: u16, value: u8) {
        self.ula.set_border(value);
    }
}

impl Device for PortFe {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.keys.reset();
        self.ula.set_border(0);
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::sinclair::KeyMatrix;
    use crate::devices::zxspectrum::Ula;
    use crate::{Bus, Device};

    use super::PortFe;

    #[test]
    fn in_with_a8_low_and_z_held_clears_bit_1() {
        let keys = KeyMatrix::new();
        let ula = Ula::new();
        let mut port = PortFe::new(keys.clone(), ula.clone());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port.clone()).unwrap();
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
        assert_eq!(bus.read_port(0x00FE), 0xFF);
        keys.set_down(0, 1, true);
        assert_eq!(bus.read_port(0xFEFE), 0xFD);
        assert_eq!(bus.read_port(0xFEFE) & 0x1F, 0x1D);
        assert_eq!(bus.read_port(0xFFFE), 0xFF);
        Device::reset(&mut port);
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_write_to_fe_stores_the_border_colour() {
        let ula = Ula::new();
        let port = PortFe::new(KeyMatrix::new(), ula.clone());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port).unwrap();
        bus.write_port(0x00FE, 0x05);
        assert_eq!(ula.border(), 5);
        bus.write_port(0xFEFE, 0x02);
        assert_eq!(ula.border(), 2);
    }
}
