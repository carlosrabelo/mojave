//! Z80 with the primary dispatch table.
//! Every primary byte, every `CB` byte, every `ED` byte, `DD`/`FD`, and interrupts are real.

use crate::{Cpu, Register, SharedBus};

/// Z80 register file.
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
    /// Opcode byte just fetched. Handlers read it after `step` has advanced `PC`.
    opcode: u8,
    nmi_line: bool,
    nmi_pending: bool,
    int_line: bool,
    data_bus: u8,
    /// `2` after `EI`, then `1` while the next instruction runs. `0` means idle.
    ei_delay: u8,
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
            opcode: 0,
            nmi_line: false,
            nmi_pending: false,
            int_line: false,
            data_bus: 0,
            ei_delay: 0,
        }
    }

    /// Level of the NMI line. A rising edge stays pending until an instruction accepts it.
    pub fn set_nmi(&mut self, active: bool) {
        if active && !self.nmi_line {
            self.nmi_pending = true;
        }
        self.nmi_line = active;
    }

    /// Level of the maskable INT line.
    pub fn set_int(&mut self, active: bool) {
        self.int_line = active;
    }

    /// Data-bus byte sampled when a maskable interrupt is accepted.
    pub fn set_data_bus(&mut self, value: u8) {
        self.data_bus = value;
    }

    fn take_interrupt(&mut self) -> Option<u32> {
        if self.nmi_pending {
            self.nmi_pending = false;
            return Some(self.service_nmi());
        }
        if self.int_line && self.iff1 {
            return Some(self.service_int());
        }
        None
    }

    fn service_nmi(&mut self) -> u32 {
        self.halted = false;
        self.ei_delay = 0;
        self.iff2 = self.iff1;
        self.iff1 = false;
        self.bump_r();
        self.push_word(self.pc);
        self.pc = 0x0066;
        self.wz = 0x0066;
        11
    }

    fn service_int(&mut self) -> u32 {
        self.halted = false;
        self.ei_delay = 0;
        self.iff1 = false;
        self.iff2 = false;
        self.bump_r();
        match self.im {
            0 => {
                let opcode = self.data_bus;
                self.opcode = opcode;
                table::PRIMARY[usize::from(opcode)](self)
            }
            2 => {
                self.push_word(self.pc);
                let address = (u16::from(self.i) << 8) | u16::from(self.data_bus);
                let low = self.read_byte(address);
                let high = self.read_byte(address.wrapping_add(1));
                self.pc = u16::from(low) | (u16::from(high) << 8);
                self.wz = address.wrapping_add(1);
                19
            }
            _ => {
                self.push_word(self.pc);
                self.pc = 0x0038;
                self.wz = 0x0038;
                13
            }
        }
    }

    fn finish_ei(&mut self) {
        if self.ei_delay == 1 {
            self.iff1 = true;
            self.iff2 = true;
            self.ei_delay = 0;
        } else if self.ei_delay == 2 {
            self.ei_delay = 1;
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

    /// Fetch one opcode byte through the page table.
    pub fn fetch_byte(&mut self, address: u16) -> u8 {
        let bus = self.bus();
        self.pages.fetch(&mut bus.borrow_mut(), address)
    }

    /// Write one byte through the page table. A read-only page misses and uses the bus.
    pub fn write_byte(&mut self, address: u16, value: u8) {
        let bus = self.bus();
        self.pages.write(&mut bus.borrow_mut(), address, value);
    }

    fn read_port(&mut self, port: u16) -> u8 {
        self.bus().borrow_mut().read_port(port)
    }

    fn write_port(&mut self, port: u16, value: u8) {
        self.bus().borrow_mut().write_port(port, value);
    }

    fn bump_r(&mut self) {
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7F);
    }

    fn a(&self) -> u8 {
        (self.af >> 8) as u8
    }

    fn f(&self) -> u8 {
        self.af as u8
    }

    fn set_a(&mut self, value: u8) {
        self.af = (self.af & 0x00FF) | (u16::from(value) << 8);
    }

    fn set_f(&mut self, value: u8) {
        self.af = (self.af & 0xFF00) | u16::from(value);
    }

    fn reg(&self, index: u8) -> u8 {
        match index {
            0 => (self.bc >> 8) as u8,
            1 => self.bc as u8,
            2 => (self.de >> 8) as u8,
            3 => self.de as u8,
            4 => (self.hl >> 8) as u8,
            5 => self.hl as u8,
            _ => self.a(),
        }
    }

    fn set_reg(&mut self, index: u8, value: u8) {
        let value = u16::from(value);
        match index {
            0 => self.bc = (self.bc & 0x00FF) | (value << 8),
            1 => self.bc = (self.bc & 0xFF00) | value,
            2 => self.de = (self.de & 0x00FF) | (value << 8),
            3 => self.de = (self.de & 0xFF00) | value,
            4 => self.hl = (self.hl & 0x00FF) | (value << 8),
            5 => self.hl = (self.hl & 0xFF00) | value,
            _ => self.set_a(value as u8),
        }
    }

    fn read_reg(&mut self, index: u8) -> u8 {
        if index == 6 {
            let address = self.hl;
            self.read_byte(address)
        } else {
            self.reg(index)
        }
    }

    fn write_reg(&mut self, index: u8, value: u8) {
        if index == 6 {
            let address = self.hl;
            self.write_byte(address, value);
        } else {
            self.set_reg(index, value);
        }
    }

    fn pair(&self, index: u8) -> u16 {
        match index {
            0 => self.bc,
            1 => self.de,
            2 => self.hl,
            _ => self.sp,
        }
    }

    fn set_pair(&mut self, index: u8, value: u16) {
        match index {
            0 => self.bc = value,
            1 => self.de = value,
            2 => self.hl = value,
            _ => self.sp = value,
        }
    }

    fn fetch(&mut self) -> u8 {
        let byte = self.fetch_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        byte
    }

    fn fetch_word(&mut self) -> u16 {
        let low = self.fetch();
        let high = self.fetch();
        u16::from(low) | (u16::from(high) << 8)
    }

    fn push_word(&mut self, value: u16) {
        self.sp = self.sp.wrapping_sub(1);
        self.write_byte(self.sp, (value >> 8) as u8);
        self.sp = self.sp.wrapping_sub(1);
        self.write_byte(self.sp, value as u8);
    }

    fn pop_word(&mut self) -> u16 {
        let address = self.sp;
        let low = self.read_byte(address);
        self.sp = address.wrapping_add(1);
        let high = self.read_byte(self.sp);
        self.sp = self.sp.wrapping_add(1);
        self.wz = address.wrapping_add(1);
        u16::from(low) | (u16::from(high) << 8)
    }

    /// `PUSH`/`POP` pairs. Index 3 is `AF`, unlike the `SP` pair of `LD`.
    fn stack_pair(&self, index: u8) -> u16 {
        match index {
            0 => self.bc,
            1 => self.de,
            2 => self.hl,
            _ => self.af,
        }
    }

    fn set_stack_pair(&mut self, index: u8, value: u16) {
        match index {
            0 => self.bc = value,
            1 => self.de = value,
            2 => self.hl = value,
            _ => self.af = value,
        }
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
        let nmi_line = self.nmi_line;
        let int_line = self.int_line;
        let data_bus = self.data_bus;
        *self = Self {
            bus: self.bus.clone(),
            pages: crate::cpu::PageTable::new(),
            nmi_line,
            int_line,
            data_bus,
            ..Self::new()
        };
        self.update_page_table();
    }

    fn step(&mut self) -> u32 {
        if let Some(cycles) = self.take_interrupt() {
            return cycles;
        }
        let cycles = if self.halted {
            let _opcode = self.read_byte(self.pc);
            self.bump_r();
            4
        } else {
            let opcode = self.fetch_byte(self.pc);
            self.bump_r();
            self.pc = self.pc.wrapping_add(1);
            self.opcode = opcode;
            table::PRIMARY[usize::from(opcode)](self)
        };
        self.finish_ei();
        cycles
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

    fn set_int(&mut self, active: bool) {
        Z80::set_int(self, active);
    }

    fn int_line(&self) -> bool {
        self.int_line
    }

    fn set_nmi(&mut self, active: bool) {
        Z80::set_nmi(self, active);
    }

    fn nmi_line(&self) -> bool {
        self.nmi_line
    }

    fn update_page_table(&mut self) {
        let Some(bus) = self.bus.clone() else {
            self.pages = crate::cpu::PageTable::new();
            return;
        };
        self.pages.refresh(&mut bus.borrow_mut());
    }
}

#[derive(Clone, Copy)]
enum IndexReg {
    Ix,
    Iy,
}

impl Z80 {
    fn index(&self, index: IndexReg) -> u16 {
        match index {
            IndexReg::Ix => self.ix,
            IndexReg::Iy => self.iy,
        }
    }

    fn set_index(&mut self, index: IndexReg, value: u16) {
        match index {
            IndexReg::Ix => self.ix = value,
            IndexReg::Iy => self.iy = value,
        }
    }

    fn index_half(&self, index: IndexReg, high: bool) -> u8 {
        let value = self.index(index);
        if high {
            (value >> 8) as u8
        } else {
            value as u8
        }
    }

    fn set_index_half(&mut self, index: IndexReg, high: bool, byte: u8) {
        let value = self.index(index);
        let next = if high {
            (value & 0x00FF) | (u16::from(byte) << 8)
        } else {
            (value & 0xFF00) | u16::from(byte)
        };
        self.set_index(index, next);
    }

    /// Signed displacement after an index prefix. `WZ` becomes that address.
    fn index_address(&mut self, index: IndexReg) -> u16 {
        let displacement = self.fetch().cast_signed();
        let address = self
            .index(index)
            .wrapping_add_signed(i16::from(displacement));
        self.wz = address;
        address
    }
}

mod flags;
mod prefix;
mod primary;
mod table;

#[cfg(test)]
mod tests;
