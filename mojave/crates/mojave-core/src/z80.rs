//! Z80 stub. `NOP` and `HALT` are real; every other opcode is a placeholder.

use crate::{Cpu, Register, SharedBus};

/// Z80 register file and placeholder `step`.
pub struct Z80 {
    bus: Option<SharedBus>,
    pages: crate::cpu::PageTable,
    af: u16,
    bc: u16,
    de: u16,
    hl: u16,
    af_alt: u16,
    bc_alt: u16,
    de_alt: u16,
    hl_alt: u16,
    ix: u16,
    iy: u16,
    sp: u16,
    pc: u16,
    wz: u16,
    i: u8,
    r: u8,
    iff1: bool,
    iff2: bool,
    im: u8,
    halted: bool,
}

impl Z80 {
    /// Power-on register file. Every field is zero and the CPU is running.
    pub fn new() -> Self {
        Self {
            bus: None,
            pages: crate::cpu::PageTable::new(),
            af: 0,
            bc: 0,
            de: 0,
            hl: 0,
            af_alt: 0,
            bc_alt: 0,
            de_alt: 0,
            hl_alt: 0,
            ix: 0,
            iy: 0,
            sp: 0,
            pc: 0,
            wz: 0,
            i: 0,
            r: 0,
            iff1: false,
            iff2: false,
            im: 0,
            halted: false,
        }
    }

    fn bus(&self) -> SharedBus {
        self.bus.clone().expect("bus installed")
    }

    /// Read one byte through the page table.
    pub fn read_byte(&mut self, address: u16) -> u8 {
        let bus = self.bus();
        self.pages.read(&mut bus.borrow_mut(), address)
    }

    /// Write one byte through the page table. A read-only page misses and uses the bus.
    pub fn write_byte(&mut self, address: u16, value: u8) {
        let bus = self.bus();
        self.pages.write(&mut bus.borrow_mut(), address, value);
    }

    fn bump_r(&mut self) {
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
    }

    fn entry(name: &'static str, value: u16) -> Register {
        Register { name, value }
    }

    fn flag(flag: u8, bit: u8) -> u16 {
        u16::from((flag >> bit) & 1)
    }
}

impl Default for Z80 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu for Z80 {
    fn reset(&mut self) {
        *self = Self {
            bus: self.bus.clone(),
            pages: crate::cpu::PageTable::new(),
            ..Self::new()
        };
        self.update_page_table();
    }

    fn step(&mut self) -> u32 {
        if self.halted {
            let _opcode = self.read_byte(self.pc.wrapping_sub(1));
            self.bump_r();
            return 4;
        }
        let opcode = self.read_byte(self.pc);
        self.bump_r();
        self.pc = self.pc.wrapping_add(1);
        dispatch::PRIMARY[usize::from(opcode)](self)
    }

    fn halted(&self) -> bool {
        self.halted
    }

    fn registers(&self) -> Vec<Register> {
        let a = (self.af >> 8) as u8;
        let f = self.af as u8;
        vec![
            Self::entry("AF", self.af),
            Self::entry("BC", self.bc),
            Self::entry("DE", self.de),
            Self::entry("HL", self.hl),
            Self::entry("AF'", self.af_alt),
            Self::entry("BC'", self.bc_alt),
            Self::entry("DE'", self.de_alt),
            Self::entry("HL'", self.hl_alt),
            Self::entry("IX", self.ix),
            Self::entry("IY", self.iy),
            Self::entry("SP", self.sp),
            Self::entry("PC", self.pc),
            Self::entry("WZ", self.wz),
            Self::entry("A", u16::from(a)),
            Self::entry("F", u16::from(f)),
            Self::entry("I", u16::from(self.i)),
            Self::entry("R", u16::from(self.r)),
            Self::entry("S", Self::flag(f, 7)),
            Self::entry("Z", Self::flag(f, 6)),
            Self::entry("H", Self::flag(f, 4)),
            Self::entry("PV", Self::flag(f, 2)),
            Self::entry("N", Self::flag(f, 1)),
            Self::entry("C", Self::flag(f, 0)),
            Self::entry("IFF1", u16::from(self.iff1)),
            Self::entry("IFF2", u16::from(self.iff2)),
            Self::entry("IM", u16::from(self.im)),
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

/// Primary opcode handlers. Prefix bytes stay in this table until their own tasks.
mod dispatch {
    use super::Z80;

    pub(crate) type Handler = fn(&mut Z80) -> u32;

    pub(crate) fn nop(_cpu: &mut Z80) -> u32 {
        4
    }

    pub(crate) fn halt(cpu: &mut Z80) -> u32 {
        cpu.halted = true;
        4
    }

    pub(crate) fn primary_stub(_cpu: &mut Z80) -> u32 {
        4
    }

    const fn table() -> [Handler; 256] {
        let mut handlers = [primary_stub as Handler; 256];
        handlers[0x00] = nop;
        handlers[0x76] = halt;
        handlers
    }

    pub(crate) static PRIMARY: [Handler; 256] = table();
}

#[cfg(test)]
mod tests {
    use super::Z80;
    use crate::{Bus, Cpu, Device};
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

    struct Seen {
        data: Vec<u8>,
        reads: Rc<RefCell<Vec<u16>>>,
    }

    impl Device for Seen {
        fn read(&mut self, address: u16) -> u8 {
            self.reads.borrow_mut().push(address);
            self.data.get(usize::from(address)).copied().unwrap_or(0)
        }

        fn write(&mut self, _address: u16, _value: u8) {}
    }

    fn value(cpu: &Z80, name: &str) -> u16 {
        cpu.registers()
            .into_iter()
            .find(|register| register.name == name)
            .unwrap()
            .value
    }

    #[test]
    fn reset_clears_the_register_file() {
        let mut cpu = Z80::new();
        cpu.af = 0x12B5;
        cpu.bc = 0x1111;
        cpu.pc = 0x4000;
        cpu.i = 0x3C;
        cpu.r = 0xFF;
        cpu.iff1 = true;
        cpu.iff2 = true;
        cpu.im = 2;
        cpu.halted = true;
        cpu.reset();
        assert!(!cpu.halted());
        let names: Vec<&str> = cpu
            .registers()
            .iter()
            .map(|register| register.name)
            .collect();
        assert_eq!(
            names,
            [
                "AF", "BC", "DE", "HL", "AF'", "BC'", "DE'", "HL'", "IX", "IY", "SP", "PC", "WZ",
                "A", "F", "I", "R", "S", "Z", "H", "PV", "N", "C", "IFF1", "IFF2", "IM",
            ]
        );
        assert!(cpu.registers().iter().all(|register| register.value == 0));
    }

    #[test]
    fn the_snapshot_splits_a_and_the_flag_bits() {
        let mut cpu = Z80::new();
        cpu.af = 0x12B5;
        cpu.iff1 = true;
        cpu.im = 2;
        assert_eq!(value(&cpu, "A"), 0x12);
        assert_eq!(value(&cpu, "F"), 0xB5);
        assert_eq!(value(&cpu, "S"), 1);
        assert_eq!(value(&cpu, "Z"), 0);
        assert_eq!(value(&cpu, "H"), 1);
        assert_eq!(value(&cpu, "PV"), 1);
        assert_eq!(value(&cpu, "N"), 0);
        assert_eq!(value(&cpu, "C"), 1);
        assert_eq!(value(&cpu, "IFF1"), 1);
        assert_eq!(value(&cpu, "IFF2"), 0);
        assert_eq!(value(&cpu, "IM"), 2);
    }

    #[test]
    fn nop_and_the_placeholder_take_four_cycles_and_increment_r() {
        let mut memory = Flat::new(0x400, false);
        memory.data[0] = 0x00;
        memory.data[1] = 0x3E;
        let reads = Rc::clone(&memory.reads);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0400, 0x0800, memory)
            .unwrap();
        let mut cpu = Z80::new();
        cpu.pc = 0x0400;
        cpu.set_bus(Rc::clone(&bus));

        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.pc, 0x0401);
        assert_eq!(value(&cpu, "R"), 1);
        assert!(!cpu.halted());

        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.pc, 0x0402);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(reads.get(), 0);
    }

    #[test]
    fn a_cached_write_lands_in_ram_without_calling_the_device() {
        let memory = Flat::new(0x400, false);
        let reads = Rc::clone(&memory.reads);
        let writes = Rc::clone(&memory.writes);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0400, 0x0800, memory)
            .unwrap();
        let mut cpu = Z80::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.write_byte(0x0402, 0xAB);
        assert_eq!(cpu.read_byte(0x0402), 0xAB);
        assert_eq!(reads.get(), 0);
        assert_eq!(writes.get(), 0);
        assert_eq!(bus.borrow_mut().read(0x0402), 0xAB);
    }

    #[test]
    fn a_read_only_page_is_not_written_through_the_cache() {
        let mut memory = Flat::new(0x400, true);
        memory.data[0] = 0x11;
        let writes = Rc::clone(&memory.writes);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0800, 0x0C00, memory)
            .unwrap();
        let mut cpu = Z80::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.write_byte(0x0800, 0x22);
        assert_eq!(cpu.read_byte(0x0800), 0x11);
        assert_eq!(writes.get(), 1);
        assert_eq!(bus.borrow_mut().read(0x0800), 0x11);
    }

    #[test]
    fn a_page_split_across_two_mappings_is_not_cached() {
        let low = Flat::new(0x200, false);
        let mut high = Flat::new(0x200, false);
        high.data[0] = 0x00;
        let reads = Rc::clone(&high.reads);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut().attach_memory(0x0000, 0x0200, low).unwrap();
        bus.borrow_mut()
            .attach_memory(0x0200, 0x0400, high)
            .unwrap();
        let mut cpu = Z80::new();
        cpu.pc = 0x0200;
        cpu.set_bus(Rc::clone(&bus));
        assert_eq!(cpu.step(), 4);
        assert_eq!(reads.get(), 1);
    }

    #[test]
    fn halt_rereads_the_opcode_and_keeps_pc() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(
                0x0000,
                0x0010,
                Seen {
                    data: vec![0x76],
                    reads: Rc::clone(&seen),
                },
            )
            .unwrap();
        let mut cpu = Z80::new();
        cpu.r = 0xFF;
        cpu.set_bus(Rc::clone(&bus));

        assert_eq!(cpu.step(), 4);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 1);
        assert_eq!(value(&cpu, "R"), 0x80);

        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.pc, 1);
        assert_eq!(value(&cpu, "R"), 0x81);
        assert_eq!(seen.borrow().as_slice(), &[0, 0]);
    }

    #[test]
    fn every_primary_opcode_is_bound_to_a_handler() {
        use super::dispatch::{self, Handler};
        use std::ptr::fn_addr_eq;

        assert_eq!(dispatch::PRIMARY.len(), 256);
        for opcode in 0u16..=255 {
            let handler = dispatch::PRIMARY[usize::from(opcode)];
            let expected: Handler = if opcode == 0x00 {
                dispatch::nop
            } else if opcode == 0x76 {
                dispatch::halt
            } else {
                dispatch::primary_stub
            };
            assert!(fn_addr_eq(handler, expected));

            let bus = Rc::new(RefCell::new(Bus::new()));
            bus.borrow_mut()
                .attach_memory(0x0000, 0x0001, Flat::new(1, false))
                .unwrap();
            bus.borrow_mut().write(0, opcode as u8);
            let mut cpu = Z80::new();
            cpu.set_bus(Rc::clone(&bus));
            assert_eq!(cpu.step(), 4);
            assert_eq!(cpu.pc, 1);
            assert_eq!(cpu.halted(), opcode == 0x76);
            assert_eq!(value(&cpu, "R"), 1);
        }
    }
}
