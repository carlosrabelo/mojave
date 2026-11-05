//! Port `0xFE`: keyboard, border, EAR, and MIC.

use crate::devices::sinclair::{Cassette, KeyMatrix};
use crate::{Device, PortDevice};

use super::Ula;

/// Port `0xFE`. Bits 0–4 are the matrix. Bit 6 is EAR. Bits 5 and 7 read as 1.
/// A write stores the border (bits 0–2) and MIC (bit 3).
#[derive(Clone)]
pub struct PortFe {
    keys: KeyMatrix,
    tape: Cassette,
    ula: Ula,
}

impl PortFe {
    /// Shared matrix, cassette, and ULA border latch.
    pub fn new(keys: KeyMatrix, tape: Cassette, ula: Ula) -> Self {
        Self { keys, tape, ula }
    }

    fn scan(&self, high: u8) -> u8 {
        let keys = (!self.keys.pressed(high)) & 0x1F;
        let ear = u8::from(self.tape.ear()) << 6;
        keys | 0xA0 | ear
    }

    fn store(&self, value: u8) {
        self.ula.set_border(value);
        // Spectrum MIC is bit 3; the shared cassette latch stores bit 0.
        self.tape.write(value >> 3);
    }
}

impl PortDevice for PortFe {
    fn read_port(&mut self, _address: u16) -> u8 {
        self.scan(0xFF)
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.store(value);
    }

    fn read_mapped_port(&mut self, port: u16, _offset: u16) -> u8 {
        self.scan((port >> 8) as u8)
    }

    fn write_mapped_port(&mut self, _port: u16, _offset: u16, value: u8) {
        self.store(value);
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
        self.ula.set_border(0);
    }

    fn tick(&mut self, cycles: u32) {
        self.tape.tick(cycles);
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::sinclair::{Cassette, KeyMatrix};
    use crate::devices::zxspectrum::Ula;
    use crate::{Bus, Device};

    use super::PortFe;

    #[test]
    fn in_with_a8_low_and_z_held_clears_bit_1() {
        let keys = KeyMatrix::new();
        let ula = Ula::new();
        let mut port = PortFe::new(keys.clone(), Cassette::new(), ula);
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
        let port = PortFe::new(KeyMatrix::new(), Cassette::new(), ula.clone());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port).unwrap();
        bus.write_port(0x00FE, 0x05);
        assert_eq!(ula.border(), 5);
        bus.write_port(0xFEFE, 0x02);
        assert_eq!(ula.border(), 2);
    }

    #[test]
    fn idle_ear_is_high_and_mic_follows_bit_3() {
        let tape = Cassette::new();
        let port = PortFe::new(KeyMatrix::new(), tape.clone(), Ula::new());
        let mut bus = Bus::new();
        bus.attach_port(0x00FE, 0x00FF, true, port).unwrap();
        assert_eq!(bus.read_port(0xFEFE) & 0x40, 0x40);
        assert!(tape.ear());
        assert!(!tape.mic());
        bus.write_port(0xFEFE, 0x08);
        assert!(tape.mic());
        assert!(tape.ear());
        assert_eq!(bus.read_port(0xFEFE) & 0x40, 0x40);
        bus.write_port(0x00FE, 0x00);
        assert!(!tape.mic());
        assert!(tape.ear());
    }
}
