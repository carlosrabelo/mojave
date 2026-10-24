//! Abstract guest CPU.
//!
//! `set_bus` stores the shared bus, then calls `update_page_table`. The default
//! hook does nothing. This module ships no Z80 or 6502.

use std::cell::RefCell;
use std::rc::Rc;

use crate::Bus;

/// Bus shared by a CPU and the machine that owns it.
pub type SharedBus = Rc<RefCell<Bus>>;

/// One named 16-bit register in a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Register {
    /// Snapshot name, such as `PC`.
    pub name: &'static str,
    /// Value at the time of the snapshot.
    pub value: u16,
}

/// Guest CPU. `step` returns the cycles just consumed.
pub trait Cpu {
    /// Restore the CPU to its power-on state. The default changes nothing.
    fn reset(&mut self) {}

    /// Run one instruction. Returns the guest cycles it consumed.
    fn step(&mut self) -> u32;

    /// True while the CPU is halted. The default is false.
    fn halted(&self) -> bool {
        false
    }

    /// Named 16-bit registers. The default snapshot is empty.
    fn registers(&self) -> Vec<Register> {
        Vec::new()
    }

    /// Store `bus` and refresh the page table.
    fn set_bus(&mut self, bus: SharedBus) {
        *self.bus_slot() = Some(bus);
        self.update_page_table();
    }

    /// Slot filled by [`Cpu::set_bus`].
    fn bus_slot(&mut self) -> &mut Option<SharedBus>;

    /// Rebuild the page table from the stored bus. The default changes nothing.
    fn update_page_table(&mut self) {}

    /// Level of the maskable interrupt line. The default changes nothing.
    fn set_int(&mut self, _active: bool) {}

    /// True while the maskable interrupt line is asserted. The default is false.
    fn int_line(&self) -> bool {
        false
    }

    /// Level of the NMI line. The default changes nothing.
    fn set_nmi(&mut self, _active: bool) {}

    /// True while the NMI line is asserted. The default is false.
    fn nmi_line(&self) -> bool {
        false
    }
}

impl Cpu for Box<dyn Cpu> {
    fn reset(&mut self) {
        (**self).reset();
    }

    fn step(&mut self) -> u32 {
        (**self).step()
    }

    fn halted(&self) -> bool {
        (**self).halted()
    }

    fn registers(&self) -> Vec<Register> {
        (**self).registers()
    }

    fn set_bus(&mut self, bus: SharedBus) {
        (**self).set_bus(bus);
    }

    fn bus_slot(&mut self) -> &mut Option<SharedBus> {
        (**self).bus_slot()
    }

    fn update_page_table(&mut self) {
        (**self).update_page_table();
    }

    fn set_int(&mut self, active: bool) {
        (**self).set_int(active);
    }

    fn int_line(&self) -> bool {
        (**self).int_line()
    }

    fn set_nmi(&mut self, active: bool) {
        (**self).set_nmi(active);
    }

    fn nmi_line(&self) -> bool {
        (**self).nmi_line()
    }
}

/// Sixty-four 1 KiB pages. A null pointer is a miss and uses the bus.
pub(crate) struct PageTable {
    read: [*mut u8; 64],
    write: [*mut u8; 64],
}

impl PageTable {
    pub(crate) fn new() -> Self {
        Self {
            read: [std::ptr::null_mut(); 64],
            write: [std::ptr::null_mut(); 64],
        }
    }

    pub(crate) fn refresh(&mut self, bus: &mut Bus) {
        for page in 0..64 {
            let window = bus.page_pointer((page as u16) << 10);
            self.read[page] = window.read;
            self.write[page] = window.write;
        }
    }

    pub(crate) fn read(&self, bus: &mut Bus, address: u16) -> u8 {
        let page = usize::from(address >> 10);
        let offset = usize::from(address & 0x03FF);
        let pointer = self.read[page];
        if pointer.is_null() {
            bus.read(address)
        } else {
            // The pointer is the first byte of this page inside one flat mapping.
            unsafe { *pointer.add(offset) }
        }
    }

    pub(crate) fn fetch(&self, bus: &mut Bus, address: u16) -> u8 {
        let page = usize::from(address >> 10);
        let offset = usize::from(address & 0x03FF);
        let pointer = self.read[page];
        if pointer.is_null() {
            bus.fetch(address)
        } else {
            unsafe { *pointer.add(offset) }
        }
    }

    pub(crate) fn write(&self, bus: &mut Bus, address: u16, value: u8) {
        let page = usize::from(address >> 10);
        let offset = usize::from(address & 0x03FF);
        let pointer = self.write[page];
        if pointer.is_null() {
            bus.write(address, value);
        } else {
            unsafe { *pointer.add(offset) = value }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cpu, Register, SharedBus};
    use crate::Memory;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Plain {
        bus: Option<SharedBus>,
    }

    impl Cpu for Plain {
        fn step(&mut self) -> u32 {
            let bus = self.bus_slot().clone().expect("bus installed");
            let mut bus = bus.borrow_mut();
            let value = bus.read(0);
            bus.write(1, value);
            1
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Recording {
        bus: Option<SharedBus>,
        halted: bool,
        page_tables: u32,
        cycles: [u32; 2],
        next_step: usize,
        pc: u16,
    }

    impl Cpu for Recording {
        fn reset(&mut self) {
            self.halted = false;
        }

        fn step(&mut self) -> u32 {
            let cycles = self.cycles[self.next_step];
            self.next_step += 1;
            let bus = self.bus_slot().clone().expect("bus installed");
            bus.borrow_mut().write(0, 0x3C);
            cycles
        }

        fn halted(&self) -> bool {
            self.halted
        }

        fn registers(&self) -> Vec<Register> {
            vec![Register {
                name: "PC",
                value: self.pc,
            }]
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }

        fn update_page_table(&mut self) {
            self.page_tables += 1;
        }
    }

    fn ram() -> SharedBus {
        let bus = Rc::new(RefCell::new(crate::Bus::new()));
        bus.borrow_mut()
            .attach_memory(0, 0x10, Memory::new(0x10, false))
            .unwrap();
        bus
    }

    #[test]
    fn default_snapshot_is_empty_and_the_hook_changes_nothing() {
        let bus = ram();
        bus.borrow_mut().write(0, 0x55);
        let mut cpu = Plain { bus: None };
        cpu.set_bus(Rc::clone(&bus));
        assert!(!cpu.halted());
        assert!(cpu.registers().is_empty());
        cpu.reset();
        cpu.update_page_table();
        assert_eq!(bus.borrow_mut().read(0), 0x55);
        assert_eq!(cpu.step(), 1);
        assert_eq!(bus.borrow_mut().read(1), 0x55);
    }

    #[test]
    fn set_bus_stores_that_bus_and_refreshes_the_page_table() {
        let first = ram();
        let second = ram();
        let mut cpu = Recording {
            bus: None,
            halted: true,
            page_tables: 0,
            cycles: [4, 7],
            next_step: 0,
            pc: 0x0100,
        };
        assert!(cpu.halted());
        cpu.set_bus(Rc::clone(&first));
        cpu.set_bus(Rc::clone(&second));
        assert_eq!(cpu.page_tables, 2);
        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.step(), 7);
        assert_eq!(second.borrow_mut().read(0), 0x3C);
        assert_eq!(first.borrow_mut().read(0), 0);
        assert_eq!(
            cpu.registers(),
            vec![Register {
                name: "PC",
                value: 0x0100,
            }]
        );
        cpu.reset();
        assert!(!cpu.halted());
    }
}
