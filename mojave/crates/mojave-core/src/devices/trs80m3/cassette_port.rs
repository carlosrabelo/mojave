//! Model III cassette on port `0xFF`. EAR and MIC only; width lives on `0xEC`.

use crate::{Cassette, Device, PortDevice};

/// Port `0xFF`. Bit 7 is EAR. A write stores MIC in bit 0.
#[derive(Clone)]
pub struct CassettePort {
    tape: Cassette,
}

impl CassettePort {
    /// Idle EAR high, MIC low.
    pub fn new() -> Self {
        Self::with_tape(Cassette::new())
    }

    /// Bound to `tape`.
    pub fn with_tape(tape: Cassette) -> Self {
        Self { tape }
    }

    /// The cassette latch this port feeds.
    pub fn tape(&self) -> Cassette {
        self.tape.clone()
    }
}

impl Default for CassettePort {
    fn default() -> Self {
        Self::new()
    }
}

impl PortDevice for CassettePort {
    fn read_port(&mut self, _address: u16) -> u8 {
        // Bit 6 stays set so an idle read matches the Model I `0xC0` sense.
        0x40 | (u8::from(self.tape.ear()) << 7)
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.tape.write(value);
    }
}

impl Device for CassettePort {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.tape.reset();
    }

    fn tick(&mut self, cycles: u32) {
        self.tape.tick(cycles);
    }
}
