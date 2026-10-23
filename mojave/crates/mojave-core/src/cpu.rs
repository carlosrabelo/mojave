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
