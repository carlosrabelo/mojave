//! Port `0xFE`: border colour. Keyboard and cassette land in later tasks.

use crate::{Device, PortDevice};

use super::Ula;

/// Low-byte decode for port `0xFE`. Writes store the border on the shared ULA.
#[derive(Clone)]
pub struct PortFe {
    ula: Ula,
}

impl PortFe {
    /// Port that updates `ula` border bits on write.
    pub fn new(ula: Ula) -> Self {
        Self { ula }
    }
}

impl PortDevice for PortFe {
    fn read_port(&mut self, _address: u16) -> u8 {
        // Idle keyboard (bits 0–4 high) and idle EAR (bit 6 high).
        0xFF
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.ula.set_border(value);
    }
}

impl Device for PortFe {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.ula.set_border(0);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Cpu, Machine, PortDevice, Z80};

    use super::PortFe;
    use crate::devices::zxspectrum::Ula;

    #[test]
    fn a_write_to_fe_stores_the_border_colour() {
        let ula = Ula::new();
        let mut port = PortFe::new(ula.clone());
        port.write_port(0, 0x05);
        assert_eq!(ula.border(), 5);
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .bus()
            .borrow_mut()
            .attach_port(0x00FE, 0x00FF, true, port.clone())
            .unwrap();
        machine.add_owned_device(port);
        machine.bus().borrow_mut().write_port(0x00FE, 0x02);
        assert_eq!(ula.border(), 2);
        assert_eq!(machine.bus().borrow_mut().read_port(0x00FE), 0xFF);
    }
}
