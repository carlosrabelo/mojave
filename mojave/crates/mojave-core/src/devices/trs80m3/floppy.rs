//! Floppy stub on ports `0xF0`–`0xF4`. Reads return `0xFF`. No command runs.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, PortDevice};

use super::Ports;

const PORTS: usize = 5;

struct Store {
    bytes: [u8; PORTS],
}

/// Idle floppy. An index pulse raises NMI only when port `0xE4` bit 7 is enabled.
#[derive(Clone)]
pub struct Floppy {
    ports: Ports,
    store: Rc<RefCell<Store>>,
}

impl Floppy {
    /// Five idle ports. Index is released.
    pub fn new(ports: Ports) -> Self {
        Self {
            ports,
            store: Rc::new(RefCell::new(Store { bytes: [0; PORTS] })),
        }
    }

    /// Assert or release the index pulse on the shared NMI status.
    pub fn set_index(&self, asserted: bool) {
        self.ports.set_index(asserted);
    }

    /// Last byte written to that port offset, when the offset is in range.
    #[cfg(test)]
    pub fn stored(&self, offset: u16) -> Option<u8> {
        self.store.borrow().bytes.get(usize::from(offset)).copied()
    }
}

impl Default for Floppy {
    fn default() -> Self {
        Self::new(Ports::new())
    }
}

impl PortDevice for Floppy {
    fn read_port(&mut self, _address: u16) -> u8 {
        0xFF
    }

    fn write_port(&mut self, address: u16, value: u8) {
        if let Some(slot) = self.store.borrow_mut().bytes.get_mut(usize::from(address)) {
            *slot = value;
        }
    }
}

impl Device for Floppy {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.store.borrow_mut().bytes = [0; PORTS];
        self.ports.set_index(false);
    }
}

#[cfg(test)]
mod tests {
    use crate::{Device, PortDevice};

    use super::Floppy;
    use crate::devices::trs80m3::Ports;

    #[test]
    fn a_write_is_stored_and_a_read_returns_ff() {
        let mut floppy = Floppy::new(Ports::new());
        assert_eq!(floppy.read_port(0), 0xFF);
        floppy.write_port(0, 0x41);
        assert_eq!(floppy.stored(0), Some(0x41));
        assert_eq!(floppy.read_port(0), 0xFF);
        floppy.write_port(4, 0x22);
        assert_eq!(floppy.stored(4), Some(0x22));
        floppy.write_port(5, 0x99);
        assert_eq!(floppy.stored(5), None);
        Device::reset(&mut floppy);
        assert_eq!(floppy.stored(0), Some(0));
    }

    #[test]
    fn index_pulse_raises_nmi_only_when_intrq_is_enabled() {
        use crate::{Cpu, Machine, Z80};

        let ports = Ports::new();
        let floppy = Floppy::new(ports.clone());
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
