//! Model I port `0xFF`. Cassette bits and the 32-column select.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Cassette, Device, PortDevice};

const WIDTH_BIT: u8 = 0x08;
const STORED_MASK: u8 = 0x0F;

struct Latch {
    stored: u8,
}

/// One port. Low-byte decode stays off. Cassette EAR comes from the shared tape.
#[derive(Clone)]
pub struct PortFf {
    latch: Rc<RefCell<Latch>>,
    tape: Cassette,
}

impl PortFf {
    /// Idle latch. A read returns `0xC0`.
    pub fn new() -> Self {
        Self::with_tape(Cassette::new())
    }

    /// Idle latch bound to `tape`.
    pub fn with_tape(tape: Cassette) -> Self {
        Self {
            latch: Rc::new(RefCell::new(Latch { stored: 0 })),
            tape,
        }
    }

    /// The cassette latch this port feeds.
    pub fn tape(&self) -> Cassette {
        self.tape.clone()
    }

    /// Bits 0–3 from the last write. Bits 0–1 are the cassette level, bit 2 the motor, bit 3 the width.
    pub fn stored(&self) -> u8 {
        self.latch.borrow().stored
    }
}

impl Default for PortFf {
    fn default() -> Self {
        Self::new()
    }
}

impl PortDevice for PortFf {
    fn read_port(&mut self, _address: u16) -> u8 {
        let stored = self.latch.borrow().stored;
        let width = u8::from((stored & WIDTH_BIT) == 0) << 6;
        let input = u8::from(self.tape.ear()) << 7;
        input | width
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.latch.borrow_mut().stored = value & STORED_MASK;
        self.tape.write(value);
    }
}

impl Device for PortFf {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.latch.borrow_mut().stored = 0;
        self.tape.reset();
    }

    fn tick(&mut self, cycles: u32) {
        self.tape.tick(cycles);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Bus, Device, PortDevice};

    use super::PortFf;

    #[test]
    fn idle_is_c0_and_bit_3_clears_bit_6_without_moving_tape() {
        let mut port = PortFf::new();
        assert_eq!(port.read_port(0), 0xC0);
        port.write_port(0, 0x07);
        assert_eq!(port.stored(), 0x07);
        assert_eq!(port.read_port(0), 0xC0);
        port.write_port(0, 0xF8);
        assert_eq!(port.stored(), 0x08);
        assert_eq!(port.read_port(0), 0x80);
        Device::reset(&mut port);
        assert_eq!(port.stored(), 0);
        assert_eq!(port.read_port(0), 0xC0);
    }

    #[test]
    fn a_low_byte_alias_does_not_reach_the_port() {
        let port = PortFf::new();
        let mut bus = Bus::new();
        bus.attach_port(0x00FF, 0x0100, false, port.clone())
            .unwrap();
        assert_eq!(bus.read_port(0x00FF), 0xC0);
        bus.write_port(0x01FF, 0x08);
        assert_eq!(port.stored(), 0);
        assert_eq!(bus.read_port(0x00FF), 0xC0);
        assert_eq!(bus.read_port(0x01FF), 0xFF);
    }
}
