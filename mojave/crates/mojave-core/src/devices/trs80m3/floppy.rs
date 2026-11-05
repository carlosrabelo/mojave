//! Floppy controller on ports `0xF0`–`0xF4`, backed by the shared FDC.

use crate::{Device, PortDevice};

use super::{Fdc, Ports};

/// Port `0xF0`–`0xF4` mirror of the memory-mapped disk latches.
///
/// An index pulse raises NMI only when port `0xE4` bit 7 is enabled.
#[derive(Clone)]
pub struct Floppy {
    ports: Ports,
    fdc: Fdc,
}

impl Floppy {
    /// Shared `fdc` and NMI index on `ports`.
    pub fn new(ports: Ports, fdc: Fdc) -> Self {
        Self { ports, fdc }
    }

    /// The floppy controller this port block drives.
    pub fn fdc(&self) -> Fdc {
        self.fdc.clone()
    }

    /// Assert or release the index pulse on the shared NMI status.
    pub fn set_index(&self, asserted: bool) {
        self.ports.set_index(asserted);
    }
}

impl PortDevice for Floppy {
    fn read_port(&mut self, address: u16) -> u8 {
        match address {
            0 => self.fdc.status(),
            1 => self.fdc.track(),
            2 => self.fdc.sector(),
            3 => self.fdc.read_data(),
            _ => 0xFF,
        }
    }

    fn write_port(&mut self, address: u16, value: u8) {
        match address {
            0 => self.fdc.command(value),
            1 => self.fdc.set_track(value),
            2 => self.fdc.set_sector(value),
            3 => self.fdc.write_data(value),
            _ => {}
        }
    }
}

impl Device for Floppy {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.ports.set_index(false);
        self.fdc.set_track(0);
        self.fdc.set_sector(1);
        if self.fdc.attached() {
            self.fdc.command(0x00);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Cpu, Device, Machine, PortDevice, Z80};

    use super::Floppy;
    use crate::Diskette;
    use crate::devices::trs80m3::fdc::{IMAGE_LEN, STATUS_DRQ};
    use crate::devices::trs80m3::{Fdc, Ports};

    #[test]
    fn port_f0_reads_a_sector_from_an_attached_image() {
        let disk = Diskette::new();
        let fdc = Fdc::new(disk.clone());
        let mut image = vec![0; IMAGE_LEN];
        image[0] = 0x5A;
        disk.attach(image);
        let mut floppy = Floppy::new(Ports::new(), fdc);
        floppy.write_port(1, 0);
        floppy.write_port(2, 1);
        floppy.write_port(0, 0x80);
        assert_eq!(floppy.read_port(0) & STATUS_DRQ, STATUS_DRQ);
        assert_eq!(floppy.read_port(3), 0x5A);
        Device::reset(&mut floppy);
    }

    #[test]
    fn index_pulse_raises_nmi_only_when_intrq_is_enabled() {
        let ports = Ports::new();
        let floppy = Floppy::new(ports.clone(), Fdc::new(Diskette::new()));
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .bus()
            .borrow_mut()
            .attach_port(0x00E0, 0x00F0, true, ports.clone())
            .unwrap();
        machine.add_owned_device(ports);
        machine.add_owned_device(floppy.clone());

        floppy.set_index(true);
        machine.tick(0);
        assert!(!machine.cpu().nmi_line());
        assert_eq!(machine.bus().borrow_mut().read_port(0x00E4), 0x7F);

        floppy.set_index(false);
        machine.tick(0);
        machine.bus().borrow_mut().write_port(0x00E4, 0x80);
        floppy.set_index(true);
        machine.tick(0);
        assert!(machine.cpu().nmi_line());
        assert_eq!(machine.bus().borrow_mut().read_port(0x00E4), 0x7F);

        floppy.set_index(false);
        machine.tick(0);
        assert!(!machine.cpu().nmi_line());
        assert_eq!(machine.bus().borrow_mut().read_port(0x00E4), 0xFF);
    }
}
