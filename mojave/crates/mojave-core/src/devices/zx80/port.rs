//! ZX-80 port `0xFE`. Keyboard rows, idle EAR, and MIC.

use crate::devices::sinclair::{Cassette, KeyMatrix};
use crate::{Device, PortDevice};

/// Port `0xFE`. Bits 5–6 read as 1. Bit 7 is EAR. A write stores MIC.
#[derive(Clone)]
pub struct PortFe {
    keys: KeyMatrix,
    tape: Cassette,
}

impl PortFe {
    /// Idle matrix and idle cassette.
    pub fn new(keys: KeyMatrix, tape: Cassette) -> Self {
        Self { keys, tape }
    }

    fn scan(&self, high: u8) -> u8 {
        let keys = (!self.keys.pressed(high)) & 0x1F;
        let ear = u8::from(self.tape.ear()) << 7;
        keys | 0x60 | ear
    }
}

impl PortDevice for PortFe {
    fn read_port(&mut self, _address: u16) -> u8 {
        self.scan(0xFF)
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.tape.write(value);
    }

    fn read_mapped_port(&mut self, port: u16, _offset: u16) -> u8 {
        self.scan((port >> 8) as u8)
    }

    fn write_mapped_port(&mut self, _port: u16, _offset: u16, value: u8) {
        self.tape.write(value);
    }
}

impl Device for PortFe {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.keys.reset();
        self.tape.reset();
    }

    fn tick(&mut self, cycles: u32) {
        self.tape.tick(cycles);
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::sinclair::{Cassette, KeyMatrix};
    use crate::{Bus, Device};

    use super::PortFe;

    #[test]
    fn in_with_a8_low_and_z_held_clears_bit_1() {
        let keys = KeyMatrix::new();
        let mut port = PortFe::new(keys.clone(), Cassette::new());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port.clone()).unwrap();
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
        assert_eq!(bus.read_port(0x00FE), 0xFF);
        keys.set_down(0, 1, true);
        assert_eq!(bus.read_port(0xFEFE), 0xFD);
        assert_eq!(bus.read_port(0xFEFE) & 0x1F, 0x1D);
        assert_eq!(bus.read_port(0xFFFE), 0xFF);
        assert_eq!(bus.read_port(0x00FF), 0xFF);
        Device::reset(&mut port);
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn idle_ear_is_high_and_a_write_stores_mic_without_an_image() {
        let tape = Cassette::new();
        let port = PortFe::new(KeyMatrix::new(), tape.clone());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port.clone()).unwrap();
        assert_eq!(bus.read_port(0xFEFE) & 0x80, 0x80);
        assert!(tape.ear());
        assert!(!tape.mic());
        bus.write_port(0xFEFE, 0x01);
        assert!(tape.mic());
        assert!(tape.ear());
        assert_eq!(bus.read_port(0xFEFE) & 0x80, 0x80);
        bus.write_port(0x00FE, 0x00);
        assert!(!tape.mic());
        assert!(tape.ear());
    }
}
