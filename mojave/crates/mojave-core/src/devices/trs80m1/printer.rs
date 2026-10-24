//! Model I printer status at `0x37E8`.

use crate::Device;

const READY: u8 = 0x3F;
const BUSY: u8 = 0xBF;

/// Status and the last byte written. Nothing consumes that byte in this spec.
#[derive(Debug, Default)]
pub struct Printer {
    data: u8,
    busy: bool,
}

impl Printer {
    /// Ready, with no stored byte.
    pub fn new() -> Self {
        Self::default()
    }

    /// The byte last written by the guest.
    pub fn data(&self) -> u8 {
        self.data
    }

    /// Set the busy flag. The guest write does not change it.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
    }
}

impl Device for Printer {
    fn read(&mut self, _address: u16) -> u8 {
        if self.busy { BUSY } else { READY }
    }

    fn write(&mut self, _address: u16, value: u8) {
        self.data = value;
    }

    fn reset(&mut self) {
        self.data = 0;
        self.busy = false;
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Printer;

    #[test]
    fn ready_is_3f_and_busy_is_bf_and_a_write_keeps_the_status() {
        let mut printer = Printer::new();
        assert_eq!(printer.read(0), 0x3F);
        printer.write(0, 0x41);
        assert_eq!(printer.data(), 0x41);
        assert_eq!(printer.read(0), 0x3F);
        printer.set_busy(true);
        assert_eq!(printer.read(0), 0xBF);
        assert_eq!(printer.data(), 0x41);
        printer.write(0, 0x22);
        assert_eq!(printer.read(0), 0xBF);
        Device::reset(&mut printer);
        assert_eq!(printer.read(0), 0x3F);
        assert_eq!(printer.data(), 0);
    }
}
