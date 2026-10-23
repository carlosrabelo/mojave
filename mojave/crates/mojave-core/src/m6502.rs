//! MOS 6502. The thirteen addressing modes are real. `step` is still the placeholder.
//!
//! The IRQ and NMI lines are stored and ignored until their opcode task.

use crate::{Cpu, Register, SharedBus};

/// One of the thirteen operand forms. Opcode tasks are what call it.
#[allow(dead_code)]
enum AddressMode {
    Implied,
    Accumulator,
    Immediate,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    Indirect,
    IndexedIndirect,
    IndirectIndexed,
    Relative,
}

/// Effective address and the page-cross penalty. Opcode tasks are what read it.
#[allow(dead_code)]
struct Operand {
    address: u16,
    extra: u32,
}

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

// `operand` stays private until an opcode task calls it.
#[allow(dead_code)]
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

    /// Form the operand of `mode`. `store` drops the page-cross cycle on the indexed modes.
    fn operand(&mut self, mode: AddressMode, store: bool) -> Operand {
        match mode {
            AddressMode::Implied | AddressMode::Accumulator => Operand {
                address: 0,
                extra: 0,
            },
            AddressMode::Immediate | AddressMode::ZeroPage => Operand {
                address: u16::from(self.fetch()),
                extra: 0,
            },
            AddressMode::ZeroPageX => Operand {
                address: u16::from(self.fetch().wrapping_add(self.x)),
                extra: 0,
            },
            AddressMode::ZeroPageY => Operand {
                address: u16::from(self.fetch().wrapping_add(self.y)),
                extra: 0,
            },
            AddressMode::Absolute => Operand {
                address: self.fetch_word(),
                extra: 0,
            },
            AddressMode::AbsoluteX => {
                let base = self.fetch_word();
                self.indexed(base, self.x, store)
            }
            AddressMode::AbsoluteY => {
                let base = self.fetch_word();
                self.indexed(base, self.y, store)
            }
            AddressMode::Indirect => {
                let pointer = self.fetch_word();
                Operand {
                    address: self.read_indirect(pointer),
                    extra: 0,
                }
            }
            AddressMode::IndexedIndirect => {
                let pointer = self.fetch().wrapping_add(self.x);
                Operand {
                    address: self.read_zero_page_word(pointer),
                    extra: 0,
                }
            }
            AddressMode::IndirectIndexed => {
                let pointer = self.fetch();
                let base = self.read_zero_page_word(pointer);
                self.indexed(base, self.y, store)
            }
            AddressMode::Relative => {
                let offset = self.fetch() as i8;
                Operand {
                    address: self.pc.wrapping_add(offset as u16),
                    extra: 0,
                }
            }
        }
    }

    /// `base + index`. A changed high byte costs one cycle, except on a store.
    fn indexed(&self, base: u16, index: u8, store: bool) -> Operand {
        let address = base.wrapping_add(u16::from(index));
        let crossed = (base ^ address) & 0xFF00 != 0;
        Operand {
            address,
            extra: u32::from(crossed && !store),
        }
    }

    fn fetch(&mut self) -> u8 {
        let byte = self.read_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        byte
    }

    fn fetch_word(&mut self) -> u16 {
        let low = self.fetch();
        let high = self.fetch();
        u16::from(low) | (u16::from(high) << 8)
    }

    /// Word at `pointer` in page 0. The high byte comes from `(pointer + 1) & 0xFF`.
    fn read_zero_page_word(&mut self, pointer: u8) -> u16 {
        let low = self.read_byte(u16::from(pointer));
        let high = self.read_byte(u16::from(pointer.wrapping_add(1)));
        u16::from(low) | (u16::from(high) << 8)
    }

    /// Word at `pointer`. A pointer ending in `0xFF` reads the high byte from `xx00`.
    fn read_indirect(&mut self, pointer: u16) -> u16 {
        let low = self.read_byte(pointer);
        let high_address = if pointer & 0x00FF == 0x00FF {
            pointer & 0xFF00
        } else {
            pointer.wrapping_add(1)
        };
        let high = self.read_byte(high_address);
        u16::from(low) | (u16::from(high) << 8)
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
    use super::{AddressMode, M6502};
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

    fn ready(pc: u16, x: u8, y: u8) -> M6502 {
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0, 0, Memory::new(0x10000, false))
            .unwrap();
        let mut cpu = M6502::new();
        cpu.pc = pc;
        cpu.x = x;
        cpu.y = y;
        cpu.set_bus(bus);
        cpu
    }

    fn plant(cpu: &mut M6502, address: u16, bytes: &[u8]) {
        for (index, byte) in bytes.iter().enumerate() {
            cpu.write_byte(address.wrapping_add(index as u16), *byte);
        }
    }

    #[test]
    fn implied_accumulator_and_immediate_consume_only_their_operand() {
        let mut cpu = ready(0x1000, 0, 0);
        plant(&mut cpu, 0x1000, &[0xAB]);
        let implied = cpu.operand(AddressMode::Implied, false);
        assert_eq!(implied.address, 0);
        assert_eq!(implied.extra, 0);
        assert_eq!(cpu.pc, 0x1000);
        let accumulator = cpu.operand(AddressMode::Accumulator, false);
        assert_eq!(accumulator.extra, 0);
        assert_eq!(cpu.pc, 0x1000);
        let immediate = cpu.operand(AddressMode::Immediate, false);
        assert_eq!(immediate.address, 0x00AB);
        assert_eq!(immediate.extra, 0);
        assert_eq!(cpu.pc, 0x1001);
    }

    #[test]
    fn zero_page_and_absolute_modes_form_the_named_address() {
        let mut cpu = ready(0x1000, 0x02, 0x03);
        plant(&mut cpu, 0x1000, &[0xFE, 0x34, 0x12, 0x10, 0x20]);
        assert_eq!(cpu.operand(AddressMode::ZeroPage, false).address, 0x00FE);
        assert_eq!(cpu.operand(AddressMode::Absolute, false).address, 0x1234);
        cpu.pc = 0x1003;
        assert_eq!(cpu.operand(AddressMode::ZeroPageX, false).address, 0x0012);
        cpu.pc = 0x1003;
        assert_eq!(cpu.operand(AddressMode::ZeroPageY, false).address, 0x0013);
        cpu.pc = 0x1000;
        assert_eq!(cpu.operand(AddressMode::ZeroPageX, false).address, 0x0000);
    }

    #[test]
    fn a_zero_page_word_wraps_inside_page_zero() {
        let mut cpu = ready(0x1000, 0x01, 0x00);
        plant(&mut cpu, 0x0000, &[0x12]);
        plant(&mut cpu, 0x00FF, &[0x34]);
        plant(&mut cpu, 0x0100, &[0x99]);
        plant(&mut cpu, 0x1000, &[0xFE, 0xFF]);
        assert_eq!(
            cpu.operand(AddressMode::IndexedIndirect, false).address,
            0x1234
        );
        cpu.pc = 0x1001;
        cpu.x = 0;
        assert_eq!(
            cpu.operand(AddressMode::IndirectIndexed, false).address,
            0x1234
        );
        assert_eq!(cpu.pc, 0x1002);
    }

    #[test]
    fn jmp_indirect_reads_the_high_byte_from_the_same_page() {
        let mut cpu = ready(0x1000, 0, 0);
        plant(&mut cpu, 0x0200, &[0x12]);
        plant(&mut cpu, 0x0201, &[0x56]);
        plant(&mut cpu, 0x02FF, &[0x34]);
        plant(&mut cpu, 0x0300, &[0x99]);
        plant(&mut cpu, 0x1000, &[0xFF, 0x02, 0x00, 0x02]);
        let wrapped = cpu.operand(AddressMode::Indirect, false);
        assert_eq!(wrapped.address, 0x1234);
        assert_eq!(wrapped.extra, 0);
        assert_eq!(cpu.pc, 0x1002);
        let linear = cpu.operand(AddressMode::Indirect, false);
        assert_eq!(linear.address, 0x5612);
        assert_eq!(cpu.pc, 0x1004);
    }

    #[test]
    fn indexed_addresses_add_a_cycle_only_when_the_page_changes() {
        let mut cpu = ready(0x1000, 0x01, 0x02);
        plant(&mut cpu, 0x0010, &[0xFF, 0x20]);
        plant(&mut cpu, 0x1000, &[0xFF, 0x20, 0x00, 0x20, 0x10]);
        let crossed = cpu.operand(AddressMode::AbsoluteX, false);
        assert_eq!(crossed.address, 0x2100);
        assert_eq!(crossed.extra, 1);
        let same_page = cpu.operand(AddressMode::AbsoluteY, false);
        assert_eq!(same_page.address, 0x2002);
        assert_eq!(same_page.extra, 0);
        cpu.pc = 0x1000;
        let store = cpu.operand(AddressMode::AbsoluteX, true);
        assert_eq!(store.address, 0x2100);
        assert_eq!(store.extra, 0);
        cpu.pc = 0x1004;
        let indirect = cpu.operand(AddressMode::IndirectIndexed, false);
        assert_eq!(indirect.address, 0x2101);
        assert_eq!(indirect.extra, 1);
        cpu.pc = 0x1004;
        let indirect_store = cpu.operand(AddressMode::IndirectIndexed, true);
        assert_eq!(indirect_store.address, 0x2101);
        assert_eq!(indirect_store.extra, 0);
    }

    #[test]
    fn a_relative_operand_is_signed_from_the_next_instruction() {
        let mut cpu = ready(0x1000, 0, 0);
        plant(&mut cpu, 0x1000, &[0xFE, 0x02]);
        assert_eq!(cpu.operand(AddressMode::Relative, false).address, 0x0FFF);
        assert_eq!(cpu.pc, 0x1001);
        let forward = cpu.operand(AddressMode::Relative, false);
        assert_eq!(forward.address, 0x1004);
        assert_eq!(forward.extra, 0);
    }
}
