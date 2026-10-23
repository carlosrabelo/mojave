//! MOS 6502 stub. `NOP` is real; every other opcode is a placeholder.
//!
//! The IRQ and NMI lines are stored and ignored until spec `005`.

use crate::{Cpu, Register, SharedBus};

/// 6502 register file and placeholder `step`.
pub struct M6502 {
    bus: Option<SharedBus>,
    pages: crate::cpu::PageTable,
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    p: u8,
    pc: u16,
    irq: bool,
    nmi: bool,
    address_mask: u16,
}

impl M6502 {
    /// Registers at zero. `P` bit 5 is already 1. The reset vector is unread.
    pub fn new() -> Self {
        Self::with_address_mask(0xFFFF)
    }

    /// Same register file, with bus addresses masked by `address_mask`.
    pub(crate) fn with_address_mask(address_mask: u16) -> Self {
        Self {
            bus: None,
            pages: crate::cpu::PageTable::new(),
            a: 0,
            x: 0,
            y: 0,
            sp: 0,
            p: 0x20,
            pc: 0,
            irq: false,
            nmi: false,
            address_mask,
        }
    }

    /// Level of the external IRQ line. Spec `005` is what acts on it.
    pub fn set_irq(&mut self, active: bool) {
        self.irq = active;
    }

    /// Level of the external NMI line. Spec `005` is what acts on the edge.
    pub fn set_nmi(&mut self, active: bool) {
        self.nmi = active;
    }

    fn bus(&self) -> SharedBus {
        self.bus.clone().expect("bus installed")
    }

    /// Read one byte through the page table.
    pub fn read_byte(&mut self, address: u16) -> u8 {
        let address = self.map_address(address);
        let bus = self.bus();
        self.pages.read(&mut bus.borrow_mut(), address)
    }

    /// Write one byte through the page table. A read-only page misses and uses the bus.
    pub fn write_byte(&mut self, address: u16, value: u8) {
        let address = self.map_address(address);
        let bus = self.bus();
        self.pages.write(&mut bus.borrow_mut(), address, value);
    }

    /// Placeholder fetch. The 6507 calls this so a later 6502 interrupt path stays off it.
    pub(crate) fn step_placeholder(&mut self) -> u32 {
        let _opcode = self.read_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        2
    }

    fn map_address(&self, address: u16) -> u16 {
        address & self.address_mask
    }

    fn status(&self) -> u8 {
        self.p | 0x20
    }

    fn entry(name: &'static str, value: u16) -> Register {
        Register { name, value }
    }
}

impl Default for M6502 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu for M6502 {
    fn reset(&mut self) {
        self.a = 0;
        self.x = 0;
        self.y = 0;
        self.sp = 0;
        self.p = 0x24;
        self.update_page_table();
        let low = self.read_byte(0xFFFC);
        let high = self.read_byte(0xFFFD);
        self.pc = u16::from(low) | (u16::from(high) << 8);
    }

    fn step(&mut self) -> u32 {
        let _lines = (self.irq, self.nmi);
        self.step_placeholder()
    }

    fn registers(&self) -> Vec<Register> {
        vec![
            Self::entry("A", u16::from(self.a)),
            Self::entry("X", u16::from(self.x)),
            Self::entry("Y", u16::from(self.y)),
            Self::entry("SP", u16::from(self.sp)),
            Self::entry("P", u16::from(self.status())),
            Self::entry("PC", self.pc),
        ]
    }

    fn bus_slot(&mut self) -> &mut Option<SharedBus> {
        &mut self.bus
    }

    fn update_page_table(&mut self) {
        let Some(bus) = self.bus.clone() else {
            self.pages = crate::cpu::PageTable::new();
            return;
        };
        self.pages.refresh(&mut bus.borrow_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::M6502;
    use crate::{Bus, Cpu, Device, Memory};
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    struct Flat {
        data: Vec<u8>,
        reads: Rc<Cell<u32>>,
        writes: Rc<Cell<u32>>,
        read_only: bool,
    }

    impl Flat {
        fn new(size: usize, read_only: bool) -> Self {
            Self {
                data: vec![0; size],
                reads: Rc::new(Cell::new(0)),
                writes: Rc::new(Cell::new(0)),
                read_only,
            }
        }
    }

    impl Device for Flat {
        fn read(&mut self, address: u16) -> u8 {
            self.reads.set(self.reads.get() + 1);
            self.data.get(usize::from(address)).copied().unwrap_or(0)
        }

        fn write(&mut self, address: u16, value: u8) {
            self.writes.set(self.writes.get() + 1);
            if self.read_only {
                return;
            }
            if let Some(slot) = self.data.get_mut(usize::from(address)) {
                *slot = value;
            }
        }

        fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
            if offset < self.data.len() {
                self.data.as_mut_ptr().wrapping_add(offset)
            } else {
                std::ptr::null_mut()
            }
        }

        fn is_read_only(&self) -> bool {
            self.read_only
        }
    }

    fn value(cpu: &M6502, name: &str) -> u16 {
        cpu.registers()
            .into_iter()
            .find(|register| register.name == name)
            .unwrap()
            .value
    }

    #[test]
    fn reset_loads_the_vector_and_sets_p() {
        let mut memory = Memory::new(0x400, false);
        memory.load(0x3FC, &[0x34, 0x12]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0xFC00, 0x0000, memory)
            .unwrap();
        let mut cpu = M6502::new();
        cpu.a = 0x11;
        cpu.x = 0x22;
        cpu.y = 0x33;
        cpu.sp = 0xFD;
        cpu.pc = 0x0100;
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        assert_eq!(value(&cpu, "A"), 0);
        assert_eq!(value(&cpu, "X"), 0);
        assert_eq!(value(&cpu, "Y"), 0);
        assert_eq!(value(&cpu, "SP"), 0);
        assert_eq!(value(&cpu, "P"), 0x24);
        assert_eq!(value(&cpu, "PC"), 0x1234);
    }

    #[test]
    fn status_bit_5_reads_as_one() {
        let mut cpu = M6502::new();
        cpu.p = 0;
        assert_eq!(value(&cpu, "P"), 0x20);
    }

    #[test]
    fn nop_and_the_placeholder_take_two_cycles() {
        let mut memory = Flat::new(0x400, false);
        memory.data[0] = 0xEA;
        memory.data[1] = 0x00;
        let reads = Rc::clone(&memory.reads);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x1000, 0x1400, memory)
            .unwrap();
        let mut cpu = M6502::new();
        cpu.pc = 0x1000;
        cpu.set_irq(true);
        cpu.set_nmi(true);
        cpu.set_bus(Rc::clone(&bus));

        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x1001);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x1002);
        assert_eq!(value(&cpu, "P"), 0x20);
        assert_eq!(reads.get(), 0);
    }

    #[test]
    fn a_read_only_page_is_not_written_through_the_cache() {
        let mut memory = Flat::new(0x400, true);
        memory.data[0] = 0x11;
        let writes = Rc::clone(&memory.writes);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x2000, 0x2400, memory)
            .unwrap();
        let mut cpu = M6502::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.write_byte(0x2000, 0x22);
        assert_eq!(cpu.read_byte(0x2000), 0x11);
        assert_eq!(writes.get(), 1);
    }
}
