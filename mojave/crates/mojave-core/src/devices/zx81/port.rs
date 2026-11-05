//! ZX-81 ports `0xFE` and `0xFD`. Keyboard, idle EAR, MIC, and the NMI generator latch.

use crate::devices::sinclair::{Cassette, KeyMatrix};
use crate::{Device, PortDevice};

use super::video::Video;

/// Port `0xFE` scans keys and EAR. A write enables SLOW and stores MIC.
///
/// `0xFD` returns to FAST. Bits 5–6 read as 1. Bit 7 is EAR. The generator
/// ignores the data byte; only bit 0 of a write to `0xFE` feeds MIC.
#[derive(Clone)]
pub struct Port {
    keys: KeyMatrix,
    tape: Cassette,
    video: Video,
}

impl Port {
    /// Idle matrix and idle cassette.
    pub fn new(keys: KeyMatrix, tape: Cassette, video: Video) -> Self {
        Self { keys, tape, video }
    }

    fn scan(&self, high: u8) -> u8 {
        let keys = (!self.keys.pressed(high)) & 0x1F;
        let ear = u8::from(self.tape.ear()) << 7;
        keys | 0x60 | ear
    }
}

impl PortDevice for Port {
    fn read_port(&mut self, address: u16) -> u8 {
        // Attached as `0xFD..0xFF`: offset 1 is `0xFE`.
        if address == 1 { self.scan(0xFF) } else { 0xFF }
    }

    fn write_port(&mut self, address: u16, value: u8) {
        match address {
            0 => self.video.set_generator(false),
            1 => {
                self.video.set_generator(true);
                self.tape.write(value);
            }
            _ => {}
        }
    }

    fn read_mapped_port(&mut self, port: u16, offset: u16) -> u8 {
        if offset == 1 {
            self.scan((port >> 8) as u8)
        } else {
            0xFF
        }
    }

    fn write_mapped_port(&mut self, _port: u16, offset: u16, value: u8) {
        self.write_port(offset, value);
    }
}

impl Device for Port {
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
    use crate::devices::zx81::Video;
    use crate::{Bus, Device};

    use super::Port;

    #[test]
    fn in_with_a8_low_and_z_held_clears_bit_1() {
        let keys = KeyMatrix::new();
        let mut port = Port::new(keys.clone(), Cassette::new(), Video::new());
        let mut bus = Bus::new();
        bus.attach_port(0x00FD, 0x00FF, true, port.clone()).unwrap();
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
        assert_eq!(bus.read_port(0x00FE), 0xFF);
        keys.set_down(0, 1, true);
        assert_eq!(bus.read_port(0xFEFE), 0xFD);
        assert_eq!(bus.read_port(0xFEFE) & 0x1F, 0x1D);
        assert_eq!(bus.read_port(0xFFFE), 0xFF);
        assert_eq!(bus.read_port(0x00FF), 0xFF);
        assert_eq!(bus.read_port(0x00FD), 0xFF);
        Device::reset(&mut port);
        assert_eq!(bus.read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a14_bit_0_is_newline_on_the_family_matrix() {
        let keys = KeyMatrix::new();
        let port = Port::new(keys.clone(), Cassette::new(), Video::new());
        let mut bus = Bus::new();
        bus.attach_port(0x00FD, 0x00FF, true, port).unwrap();
        keys.set_down(6, 0, true);
        assert_eq!(bus.read_port(0xBFFE), 0xFE);
        assert_eq!(bus.read_port(0xBFFE) & 0x1F, 0x1E);
    }

    #[test]
    fn idle_ear_is_high_and_a_write_stores_mic_without_an_image() {
        let tape = Cassette::new();
        let port = Port::new(KeyMatrix::new(), tape.clone(), Video::new());
        let mut bus = Bus::new();
        bus.attach_port(0x00FD, 0x00FF, true, port).unwrap();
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
        bus.write_port(0x00FD, 0x01);
        assert!(!tape.mic());
    }
}
