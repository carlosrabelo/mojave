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
                dispatch::PRIMARY[usize::from(opcode)](self)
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
        let byte = self.read_byte(self.pc);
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
            let opcode = self.read_byte(self.pc);
            self.bump_r();
            self.pc = self.pc.wrapping_add(1);
            self.opcode = opcode;
            dispatch::PRIMARY[usize::from(opcode)](self)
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

/// Primary opcode handlers. `DD` selects `IX` and `FD` selects `IY`.
mod dispatch {
    use super::{IndexReg, Z80};

    pub(crate) type Handler = fn(&mut Z80) -> u32;

    const FLAG_S: u8 = 0x80;
    const FLAG_Z: u8 = 0x40;
    const FLAG_H: u8 = 0x10;
    const FLAG_PV: u8 = 0x04;
    const FLAG_N: u8 = 0x02;
    const FLAG_C: u8 = 0x01;
    /// Bits 3 and 5 of `F` copy the result byte on an 8-bit result.
    const FLAG_UNDOC: u8 = 0x28;
    const FLAG_SZPV_UNDOC: u8 = FLAG_S | FLAG_Z | FLAG_PV | FLAG_UNDOC;

    pub(crate) fn nop(_cpu: &mut Z80) -> u32 {
        4
    }

    pub(crate) fn halt(cpu: &mut Z80) -> u32 {
        cpu.halted = true;
        4
    }

    pub(crate) fn di(cpu: &mut Z80) -> u32 {
        cpu.iff1 = false;
        cpu.iff2 = false;
        cpu.ei_delay = 0;
        4
    }

    pub(crate) fn ei(cpu: &mut Z80) -> u32 {
        cpu.ei_delay = 2;
        4
    }

    /// `LD r,r'`. `(HL)` takes the memory timing. `0x76` is `HALT`, not this handler.
    pub(crate) fn ld_r_r(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let z = cpu.opcode & 7;
        let value = cpu.read_reg(z);
        cpu.write_reg(y, value);
        if y == 6 || z == 6 { 7 } else { 4 }
    }

    /// `ADD` `ADC` `SUB` `SBC` `AND` `XOR` `OR` `CP` on `A`. `CP` leaves `A`.
    pub(crate) fn alu_a(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let z = cpu.opcode & 7;
        let value = cpu.read_reg(z);
        apply_alu(cpu, y, value);
        if z == 6 { 7 } else { 4 }
    }

    fn apply_alu(cpu: &mut Z80, y: u8, value: u8) {
        let a = cpu.a();
        let old = cpu.f();
        let carry_in = old & FLAG_C;
        let (result, mut flags) = match y {
            0 => add_flags(a, value, 0),
            1 => add_flags(a, value, carry_in),
            2 | 7 => sub_flags(a, value, 0),
            3 => sub_flags(a, value, carry_in),
            4 => logic_flags(a & value, true),
            5 => logic_flags(a ^ value, false),
            _ => logic_flags(a | value, false),
        };
        if y == 7 {
            flags = (flags & !FLAG_UNDOC) | (a & FLAG_UNDOC);
        } else {
            cpu.set_a(result);
        }
        cpu.set_f(flags);
    }

    fn add_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
        let sum = u16::from(a) + u16::from(value) + u16::from(carry);
        let result = sum as u8;
        let half = (a & 0x0F) + (value & 0x0F) + carry > 0x0F;
        let overflow = ((a ^ result) & (value ^ result) & 0x80) != 0;
        (result, pack(result, half, overflow, false, sum > 0xFF))
    }

    fn sub_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
        let diff = i16::from(a) - i16::from(value) - i16::from(carry);
        let result = diff as u8;
        let half = (a & 0x0F) < (value & 0x0F) + carry;
        let overflow = ((a ^ value) & (a ^ result) & 0x80) != 0;
        (result, pack(result, half, overflow, true, diff < 0))
    }

    fn logic_flags(result: u8, half: bool) -> (u8, u8) {
        let parity = result.count_ones().is_multiple_of(2);
        (result, pack(result, half, parity, false, false))
    }

    fn pack(result: u8, half: bool, pv: bool, subtract: bool, carry: bool) -> u8 {
        let mut out = result & FLAG_UNDOC;
        if result & 0x80 != 0 {
            out |= FLAG_S;
        }
        if result == 0 {
            out |= FLAG_Z;
        }
        if half {
            out |= FLAG_H;
        }
        if pv {
            out |= FLAG_PV;
        }
        if subtract {
            out |= FLAG_N;
        }
        if carry {
            out |= FLAG_C;
        }
        out
    }

    pub(crate) fn primary_stub(_cpu: &mut Z80) -> u32 {
        4
    }

    /// Loads, `INC`/`DEC`, `ADD HL`, and the accumulator ops in `00`–`3F`.
    /// `DJNZ` and `JR` are not bound here.
    pub(crate) fn loads_and_pairs(cpu: &mut Z80) -> u32 {
        match cpu.opcode & 7 {
            0 => exchange_af(cpu),
            1 => pair_immediate_or_add(cpu),
            2 => indirect_load(cpu),
            3 => inc_or_dec_pair(cpu),
            4 => inc_reg(cpu),
            5 => dec_reg(cpu),
            6 => load_reg_immediate(cpu),
            _ => accumulator_op(cpu),
        }
    }

    fn exchange_af(cpu: &mut Z80) -> u32 {
        std::mem::swap(&mut cpu.af, &mut cpu.af_alt);
        4
    }

    fn pair_immediate_or_add(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let pair = y >> 1;
        if y & 1 == 0 {
            let value = cpu.fetch_word();
            cpu.set_pair(pair, value);
            10
        } else {
            add_hl(cpu, pair);
            11
        }
    }

    fn add_hl(cpu: &mut Z80, pair: u8) {
        let hl = cpu.hl;
        let value = cpu.pair(pair);
        let sum = u32::from(hl) + u32::from(value);
        let mut flags = cpu.f() & FLAG_SZPV_UNDOC;
        if (hl & 0x0FFF) + (value & 0x0FFF) > 0x0FFF {
            flags |= FLAG_H;
        }
        if sum > 0xFFFF {
            flags |= FLAG_C;
        }
        cpu.hl = sum as u16;
        cpu.set_f(flags);
    }

    fn indirect_load(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        match y {
            0 => {
                let address = cpu.bc;
                let value = cpu.a();
                cpu.write_byte(address, value);
                cpu.wz = address.wrapping_add(1);
                7
            }
            1 => {
                let address = cpu.bc;
                let value = cpu.read_byte(address);
                cpu.set_a(value);
                cpu.wz = address.wrapping_add(1);
                7
            }
            2 => {
                let address = cpu.de;
                let value = cpu.a();
                cpu.write_byte(address, value);
                cpu.wz = address.wrapping_add(1);
                7
            }
            3 => {
                let address = cpu.de;
                let value = cpu.read_byte(address);
                cpu.set_a(value);
                cpu.wz = address.wrapping_add(1);
                7
            }
            4 => {
                let address = cpu.fetch_word();
                let hl = cpu.hl;
                cpu.write_byte(address, hl as u8);
                cpu.write_byte(address.wrapping_add(1), (hl >> 8) as u8);
                cpu.wz = address.wrapping_add(1);
                16
            }
            5 => {
                let address = cpu.fetch_word();
                let low = cpu.read_byte(address);
                let high = cpu.read_byte(address.wrapping_add(1));
                cpu.hl = u16::from(low) | (u16::from(high) << 8);
                cpu.wz = address.wrapping_add(1);
                16
            }
            6 => {
                let address = cpu.fetch_word();
                let value = cpu.a();
                cpu.write_byte(address, value);
                cpu.wz = address.wrapping_add(1);
                13
            }
            _ => {
                let address = cpu.fetch_word();
                let value = cpu.read_byte(address);
                cpu.set_a(value);
                cpu.wz = address.wrapping_add(1);
                13
            }
        }
    }

    fn inc_or_dec_pair(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let pair = y >> 1;
        let value = cpu.pair(pair);
        let result = if y & 1 == 0 {
            value.wrapping_add(1)
        } else {
            value.wrapping_sub(1)
        };
        cpu.set_pair(pair, result);
        6
    }

    fn inc_reg(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let old = cpu.read_reg(y);
        let (result, flags) = inc8(old, cpu.f());
        cpu.write_reg(y, result);
        cpu.set_f(flags);
        if y == 6 { 11 } else { 4 }
    }

    fn dec_reg(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let old = cpu.read_reg(y);
        let (result, flags) = dec8(old, cpu.f());
        cpu.write_reg(y, result);
        cpu.set_f(flags);
        if y == 6 { 11 } else { 4 }
    }

    fn load_reg_immediate(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let value = cpu.fetch();
        cpu.write_reg(y, value);
        if y == 6 { 10 } else { 7 }
    }

    fn accumulator_op(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let (value, flags) = match y {
            0 => rlca(cpu.a(), cpu.f()),
            1 => rrca(cpu.a(), cpu.f()),
            2 => rla(cpu.a(), cpu.f()),
            3 => rra(cpu.a(), cpu.f()),
            4 => daa(cpu.a(), cpu.f()),
            5 => cpl(cpu.a(), cpu.f()),
            6 => scf(cpu.a(), cpu.f()),
            _ => ccf(cpu.a(), cpu.f()),
        };
        cpu.set_a(value);
        cpu.set_f(flags);
        4
    }

    fn inc8(value: u8, flags: u8) -> (u8, u8) {
        let result = value.wrapping_add(1);
        let mut out = (flags & FLAG_C) | (result & FLAG_UNDOC);
        if result & 0x80 != 0 {
            out |= FLAG_S;
        }
        if result == 0 {
            out |= FLAG_Z;
        }
        if value & 0x0F == 0x0F {
            out |= FLAG_H;
        }
        if value == 0x7F {
            out |= FLAG_PV;
        }
        (result, out)
    }

    fn dec8(value: u8, flags: u8) -> (u8, u8) {
        let result = value.wrapping_sub(1);
        let mut out = (flags & FLAG_C) | (result & FLAG_UNDOC);
        if result & 0x80 != 0 {
            out |= FLAG_S;
        }
        if result == 0 {
            out |= FLAG_Z;
        }
        if value & 0x0F == 0 {
            out |= FLAG_H;
        }
        if value == 0x80 {
            out |= FLAG_PV;
        }
        out |= FLAG_N;
        (result, out)
    }

    fn keep_rotate(result: u8, flags: u8, carry: u8) -> u8 {
        (flags & (FLAG_S | FLAG_Z | FLAG_PV)) | (result & FLAG_UNDOC) | carry
    }

    fn rlca(a: u8, flags: u8) -> (u8, u8) {
        let carry = a >> 7;
        let result = (a << 1) | carry;
        (result, keep_rotate(result, flags, carry))
    }

    fn rrca(a: u8, flags: u8) -> (u8, u8) {
        let carry = a & FLAG_C;
        let result = (a >> 1) | (carry << 7);
        (result, keep_rotate(result, flags, carry))
    }

    fn rla(a: u8, flags: u8) -> (u8, u8) {
        let carry = a >> 7;
        let result = (a << 1) | (flags & FLAG_C);
        (result, keep_rotate(result, flags, carry))
    }

    fn rra(a: u8, flags: u8) -> (u8, u8) {
        let carry = a & FLAG_C;
        let result = (a >> 1) | ((flags & FLAG_C) << 7);
        (result, keep_rotate(result, flags, carry))
    }

    fn cpl(a: u8, flags: u8) -> (u8, u8) {
        let result = !a;
        let kept = flags & (FLAG_S | FLAG_Z | FLAG_PV | FLAG_C);
        (result, kept | FLAG_H | FLAG_N | (result & FLAG_UNDOC))
    }

    fn scf(a: u8, flags: u8) -> (u8, u8) {
        let kept = flags & (FLAG_S | FLAG_Z | FLAG_PV);
        (a, kept | FLAG_C | (a & FLAG_UNDOC))
    }

    fn ccf(a: u8, flags: u8) -> (u8, u8) {
        let mut out = (flags & (FLAG_S | FLAG_Z | FLAG_PV)) | (a & FLAG_UNDOC);
        if flags & FLAG_C == 0 {
            out |= FLAG_C;
        } else {
            out |= FLAG_H;
        }
        (a, out)
    }

    fn daa(a: u8, flags: u8) -> (u8, u8) {
        let subtract = flags & FLAG_N != 0;
        let half = flags & FLAG_H != 0;
        let mut carry = flags & FLAG_C != 0;
        let mut adjust = 0u8;
        if subtract {
            if carry {
                adjust |= 0x60;
            }
            if half {
                adjust |= 0x06;
            }
        } else {
            if carry || a > 0x99 {
                adjust |= 0x60;
                carry = true;
            }
            if half || (a & 0x0F) > 0x09 {
                adjust |= 0x06;
            }
        }
        let result = if subtract {
            a.wrapping_sub(adjust)
        } else {
            a.wrapping_add(adjust)
        };
        let new_half = if subtract {
            half && (a & 0x0F) < 6
        } else {
            (a & 0x0F) + (adjust & 0x0F) > 0x0F
        };
        let mut out = (flags & FLAG_N) | (result & FLAG_UNDOC);
        if result & 0x80 != 0 {
            out |= FLAG_S;
        }
        if result == 0 {
            out |= FLAG_Z;
        }
        if new_half {
            out |= FLAG_H;
        }
        if result.count_ones() % 2 == 0 {
            out |= FLAG_PV;
        }
        if carry {
            out |= FLAG_C;
        }
        (result, out)
    }

    /// `JR`, `DJNZ`, `JP`, `CALL`, `RET`, `RST`, `PUSH`, and `POP`.
    pub(crate) fn control(cpu: &mut Z80) -> u32 {
        let opcode = cpu.opcode;
        match opcode {
            0x10 => djnz(cpu),
            0x18 => {
                jump_relative(cpu);
                12
            }
            0x20 | 0x28 | 0x30 | 0x38 => jr_cc(cpu),
            0xC3 => {
                let dest = cpu.fetch_word();
                cpu.wz = dest;
                cpu.pc = dest;
                10
            }
            0xC9 => {
                cpu.pc = cpu.pop_word();
                cpu.wz = cpu.pc;
                10
            }
            0xCD => call_abs(cpu),
            0xE9 => {
                cpu.wz = cpu.hl;
                cpu.pc = cpu.hl;
                4
            }
            _ if (opcode & 7) == 0 => ret_cc(cpu),
            _ if (opcode & 7) == 1 => pop_pair(cpu),
            _ if (opcode & 7) == 2 => jp_cc(cpu),
            _ if (opcode & 7) == 4 => call_cc(cpu),
            _ if (opcode & 7) == 5 => push_pair(cpu),
            _ if (opcode & 7) == 7 => rst(cpu),
            _ => 4,
        }
    }

    /// `ADD` `ADC` `SUB` `SBC` `AND` `XOR` `OR` `CP` with an immediate operand.
    pub(crate) fn alu_immediate(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let value = cpu.fetch();
        apply_alu(cpu, y, value);
        7
    }

    /// `OUT (n),A`. The port is `(A << 8) | n`, then `WZ` becomes that address plus one.
    pub(crate) fn out_n_a(cpu: &mut Z80) -> u32 {
        let n = cpu.fetch();
        let address = (u16::from(cpu.a()) << 8) | u16::from(n);
        cpu.write_port(address, cpu.a());
        cpu.wz = address.wrapping_add(1);
        11
    }

    /// `IN A,(n)`. Flags stay. `WZ` becomes the port address plus one.
    pub(crate) fn in_a_n(cpu: &mut Z80) -> u32 {
        let n = cpu.fetch();
        let address = (u16::from(cpu.a()) << 8) | u16::from(n);
        let value = cpu.read_port(address);
        cpu.set_a(value);
        cpu.wz = address.wrapping_add(1);
        11
    }

    /// `EXX` swaps `BC` `DE` `HL` with the alternate bank. `AF` stays.
    pub(crate) fn exx(cpu: &mut Z80) -> u32 {
        std::mem::swap(&mut cpu.bc, &mut cpu.bc_alt);
        std::mem::swap(&mut cpu.de, &mut cpu.de_alt);
        std::mem::swap(&mut cpu.hl, &mut cpu.hl_alt);
        4
    }

    /// `EX (SP),HL`. The word read at `SP` sets `WZ` to `SP + 1`.
    pub(crate) fn ex_sp_hl(cpu: &mut Z80) -> u32 {
        let sp = cpu.sp;
        let low = cpu.read_byte(sp);
        let high = cpu.read_byte(sp.wrapping_add(1));
        let stacked = u16::from(low) | (u16::from(high) << 8);
        cpu.wz = sp.wrapping_add(1);
        let value = cpu.hl;
        cpu.write_byte(sp, value as u8);
        cpu.write_byte(sp.wrapping_add(1), (value >> 8) as u8);
        cpu.hl = stacked;
        19
    }

    /// `EX DE,HL`.
    pub(crate) fn ex_de_hl(cpu: &mut Z80) -> u32 {
        std::mem::swap(&mut cpu.de, &mut cpu.hl);
        4
    }

    /// `LD SP,HL`.
    pub(crate) fn ld_sp_hl(cpu: &mut Z80) -> u32 {
        cpu.sp = cpu.hl;
        6
    }

    pub(crate) const fn is_control(opcode: u8) -> bool {
        match opcode {
            0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => true,
            0xC0..=0xFF => match opcode & 7 {
                0 | 2 | 4 | 7 => true,
                1 => (opcode & 0x08) == 0 || opcode == 0xC9 || opcode == 0xE9,
                3 => opcode == 0xC3,
                5 => (opcode & 0x08) == 0 || opcode == 0xCD,
                _ => false,
            },
            _ => false,
        }
    }

    fn condition(cpu: &Z80, cond: u8) -> bool {
        let flags = cpu.f();
        match cond {
            0 => flags & FLAG_Z == 0,
            1 => flags & FLAG_Z != 0,
            2 => flags & FLAG_C == 0,
            3 => flags & FLAG_C != 0,
            4 => flags & FLAG_PV == 0,
            5 => flags & FLAG_PV != 0,
            6 => flags & FLAG_S == 0,
            _ => flags & FLAG_S != 0,
        }
    }

    fn jump_relative(cpu: &mut Z80) {
        let disp = cpu.fetch().cast_signed();
        cpu.pc = cpu.pc.wrapping_add_signed(i16::from(disp));
        cpu.wz = cpu.pc;
    }

    fn djnz(cpu: &mut Z80) -> u32 {
        let b = cpu.reg(0).wrapping_sub(1);
        cpu.set_reg(0, b);
        if b == 0 {
            let _disp = cpu.fetch();
            8
        } else {
            jump_relative(cpu);
            13
        }
    }

    fn jr_cc(cpu: &mut Z80) -> u32 {
        let cond = (cpu.opcode >> 3) & 3;
        if condition(cpu, cond) {
            jump_relative(cpu);
            12
        } else {
            let _disp = cpu.fetch();
            7
        }
    }

    fn ret_cc(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        if condition(cpu, y) {
            cpu.pc = cpu.pop_word();
            cpu.wz = cpu.pc;
            11
        } else {
            5
        }
    }

    fn jp_cc(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let dest = cpu.fetch_word();
        if condition(cpu, y) {
            cpu.wz = dest;
            cpu.pc = dest;
        }
        10
    }

    fn call_abs(cpu: &mut Z80) -> u32 {
        let dest = cpu.fetch_word();
        let ret = cpu.pc;
        cpu.push_word(ret);
        cpu.wz = dest;
        cpu.pc = dest;
        17
    }

    fn call_cc(cpu: &mut Z80) -> u32 {
        let y = (cpu.opcode >> 3) & 7;
        let dest = cpu.fetch_word();
        if condition(cpu, y) {
            let ret = cpu.pc;
            cpu.push_word(ret);
            cpu.wz = dest;
            cpu.pc = dest;
            17
        } else {
            10
        }
    }

    fn rst(cpu: &mut Z80) -> u32 {
        let ret = cpu.pc;
        cpu.push_word(ret);
        cpu.pc = u16::from(cpu.opcode & 0x38);
        cpu.wz = cpu.pc;
        11
    }

    fn pop_pair(cpu: &mut Z80) -> u32 {
        let pair = ((cpu.opcode >> 3) & 7) >> 1;
        let value = cpu.pop_word();
        cpu.set_stack_pair(pair, value);
        10
    }

    fn push_pair(cpu: &mut Z80) -> u32 {
        let pair = ((cpu.opcode >> 3) & 7) >> 1;
        let value = cpu.stack_pair(pair);
        cpu.push_word(value);
        11
    }

    /// `CB` shifts, rotates, `BIT`, `SET`, and `RES`. The prefix byte is already fetched.
    pub(crate) fn cb(cpu: &mut Z80) -> u32 {
        let opcode = cpu.fetch();
        cpu.bump_r();
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let value = cpu.read_reg(z);
        let memory = z == 6;
        match x {
            0 => {
                let (result, flags) = shift(y, value, cpu.f());
                cpu.write_reg(z, result);
                cpu.set_f(flags);
            }
            1 => cpu.set_f(bit_flags(y, value, cpu.f(), memory, cpu.wz)),
            2 => cpu.write_reg(z, value & !(1u8 << y)),
            _ => cpu.write_reg(z, value | (1u8 << y)),
        }
        if !memory {
            8
        } else if x == 1 {
            12
        } else {
            15
        }
    }

    fn shift(op: u8, value: u8, old: u8) -> (u8, u8) {
        let carry_in = (old & FLAG_C) != 0;
        let (result, carry) = match op {
            0 => (value.rotate_left(1), (value & 0x80) != 0),
            1 => (value.rotate_right(1), (value & 0x01) != 0),
            2 => (
                value.wrapping_shl(1) | u8::from(carry_in),
                (value & 0x80) != 0,
            ),
            3 => (
                (value >> 1) | (u8::from(carry_in) << 7),
                (value & 0x01) != 0,
            ),
            4 => (value.wrapping_shl(1), (value & 0x80) != 0),
            5 => ((value >> 1) | (value & 0x80), (value & 0x01) != 0),
            6 => (value.wrapping_shl(1) | 1, (value & 0x80) != 0),
            _ => (value >> 1, (value & 0x01) != 0),
        };
        (result, shift_flags(result, carry))
    }

    fn shift_flags(result: u8, carry: bool) -> u8 {
        let mut flags = result & FLAG_UNDOC;
        if (result & 0x80) != 0 {
            flags |= FLAG_S;
        }
        if result == 0 {
            flags |= FLAG_Z;
        }
        if result.count_ones().is_multiple_of(2) {
            flags |= FLAG_PV;
        }
        if carry {
            flags |= FLAG_C;
        }
        flags
    }

    fn bit_flags(n: u8, value: u8, old: u8, memory: bool, wz: u16) -> u8 {
        let source = if memory { (wz >> 8) as u8 } else { value };
        let mut flags = (old & FLAG_C) | (source & FLAG_UNDOC) | FLAG_H;
        if (value & (1u8 << n)) == 0 {
            flags |= FLAG_Z | FLAG_PV;
        }
        if n == 7 && (value & 0x80) != 0 {
            flags |= FLAG_S;
        }
        flags
    }

    /// Every `ED` second byte. Duplicates share the documented effect. The rest are 8-cycle `NOP`s.
    pub(crate) fn ed(cpu: &mut Z80) -> u32 {
        let opcode = cpu.fetch();
        cpu.bump_r();
        match opcode {
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x78 => in_c(cpu, (opcode >> 3) & 7),
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x79 => out_c(cpu, (opcode >> 3) & 7),
            0x42 | 0x52 | 0x62 | 0x72 => {
                let value = cpu.pair((opcode >> 4) & 3);
                sbc_hl(cpu, value)
            }
            0x4A | 0x5A | 0x6A | 0x7A => {
                let value = cpu.pair((opcode >> 4) & 3);
                adc_hl(cpu, value)
            }
            0x43 | 0x53 | 0x63 | 0x73 => store_pair(cpu, (opcode >> 4) & 3),
            0x4B | 0x5B | 0x6B | 0x7B => load_pair(cpu, (opcode >> 4) & 3),
            0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => neg(cpu),
            0x45 | 0x55 | 0x65 | 0x75 | 0x4D | 0x5D | 0x6D | 0x7D => retn(cpu),
            0x46 | 0x4E | 0x66 | 0x6E => {
                cpu.im = 0;
                8
            }
            0x56 | 0x76 => {
                cpu.im = 1;
                8
            }
            0x5E | 0x7E => {
                cpu.im = 2;
                8
            }
            0x70 => in_f(cpu),
            0x71 => out_zero(cpu),
            0x77 | 0x7F => 8,
            0x47 => {
                cpu.i = cpu.a();
                9
            }
            0x4F => {
                cpu.r = cpu.a();
                9
            }
            0x57 => ld_a_ir(cpu, cpu.i),
            0x5F => ld_a_ir(cpu, cpu.r),
            0x67 => rrd(cpu),
            0x6F => rld(cpu),
            0xA0 => block_ld(cpu, 1, false),
            0xA8 => block_ld(cpu, -1, false),
            0xB0 => block_ld(cpu, 1, true),
            0xB8 => block_ld(cpu, -1, true),
            0xA1 => block_cp(cpu, 1, false),
            0xA9 => block_cp(cpu, -1, false),
            0xB1 => block_cp(cpu, 1, true),
            0xB9 => block_cp(cpu, -1, true),
            0xA2 => block_in(cpu, 1, false),
            0xAA => block_in(cpu, -1, false),
            0xB2 => block_in(cpu, 1, true),
            0xBA => block_in(cpu, -1, true),
            0xA3 => block_out(cpu, 1, false),
            0xAB => block_out(cpu, -1, false),
            0xB3 => block_out(cpu, 1, true),
            0xBB => block_out(cpu, -1, true),
            _ => 8,
        }
    }

    fn in_c(cpu: &mut Z80, reg: u8) -> u32 {
        let value = cpu.read_port(cpu.bc);
        let flags = io_flags(value, cpu.f());
        cpu.set_reg(reg, value);
        cpu.set_f(flags);
        12
    }

    fn out_c(cpu: &mut Z80, reg: u8) -> u32 {
        let value = cpu.reg(reg);
        let port = cpu.bc;
        cpu.write_port(port, value);
        12
    }

    fn in_f(cpu: &mut Z80) -> u32 {
        let value = cpu.read_port(cpu.bc);
        cpu.set_f(io_flags(value, cpu.f()));
        12
    }

    fn out_zero(cpu: &mut Z80) -> u32 {
        let port = cpu.bc;
        cpu.write_port(port, 0);
        12
    }

    fn io_flags(value: u8, old: u8) -> u8 {
        let mut flags = (old & FLAG_C) | (value & FLAG_UNDOC);
        if (value & 0x80) != 0 {
            flags |= FLAG_S;
        }
        if value == 0 {
            flags |= FLAG_Z;
        }
        if value.count_ones().is_multiple_of(2) {
            flags |= FLAG_PV;
        }
        flags
    }

    fn sbc_hl(cpu: &mut Z80, value: u16) -> u32 {
        let hl = cpu.hl;
        let carry = u16::from((cpu.f() & FLAG_C) != 0);
        let result = hl.wrapping_sub(value).wrapping_sub(carry);
        let mut flags = cpu.f() & FLAG_UNDOC;
        if (result & 0x8000) != 0 {
            flags |= FLAG_S;
        }
        if result == 0 {
            flags |= FLAG_Z;
        }
        if (hl & 0x0FFF) < (value & 0x0FFF) + carry {
            flags |= FLAG_H;
        }
        if ((hl ^ value) & (hl ^ result) & 0x8000) != 0 {
            flags |= FLAG_PV;
        }
        flags |= FLAG_N;
        if u32::from(hl) < u32::from(value) + u32::from(carry) {
            flags |= FLAG_C;
        }
        cpu.hl = result;
        cpu.set_f(flags);
        15
    }

    fn adc_hl(cpu: &mut Z80, value: u16) -> u32 {
        let hl = cpu.hl;
        let carry = u16::from((cpu.f() & FLAG_C) != 0);
        let sum = u32::from(hl) + u32::from(value) + u32::from(carry);
        let result = sum as u16;
        let mut flags = cpu.f() & FLAG_UNDOC;
        if (result & 0x8000) != 0 {
            flags |= FLAG_S;
        }
        if result == 0 {
            flags |= FLAG_Z;
        }
        if (hl & 0x0FFF) + (value & 0x0FFF) + carry > 0x0FFF {
            flags |= FLAG_H;
        }
        if ((hl ^ result) & (value ^ result) & 0x8000) != 0 {
            flags |= FLAG_PV;
        }
        if sum > 0xFFFF {
            flags |= FLAG_C;
        }
        cpu.hl = result;
        cpu.set_f(flags);
        15
    }

    fn store_pair(cpu: &mut Z80, pair: u8) -> u32 {
        let address = cpu.fetch_word();
        let value = cpu.pair(pair);
        cpu.write_byte(address, value as u8);
        cpu.write_byte(address.wrapping_add(1), (value >> 8) as u8);
        cpu.wz = address.wrapping_add(1);
        20
    }

    fn load_pair(cpu: &mut Z80, pair: u8) -> u32 {
        let address = cpu.fetch_word();
        let low = cpu.read_byte(address);
        let high = cpu.read_byte(address.wrapping_add(1));
        cpu.set_pair(pair, u16::from(low) | (u16::from(high) << 8));
        cpu.wz = address.wrapping_add(1);
        20
    }

    fn neg(cpu: &mut Z80) -> u32 {
        let (result, flags) = sub_flags(0, cpu.a(), 0);
        cpu.set_a(result);
        cpu.set_f(flags);
        8
    }

    fn retn(cpu: &mut Z80) -> u32 {
        cpu.pc = cpu.pop_word();
        cpu.wz = cpu.pc;
        cpu.iff1 = cpu.iff2;
        14
    }

    fn ld_a_ir(cpu: &mut Z80, value: u8) -> u32 {
        let mut flags = (cpu.f() & FLAG_C) | (value & FLAG_UNDOC);
        if (value & 0x80) != 0 {
            flags |= FLAG_S;
        }
        if value == 0 {
            flags |= FLAG_Z;
        }
        if cpu.iff2 {
            flags |= FLAG_PV;
        }
        cpu.set_a(value);
        cpu.set_f(flags);
        9
    }

    fn rld(cpu: &mut Z80) -> u32 {
        let a = cpu.a();
        let mem = cpu.read_byte(cpu.hl);
        let new_a = (a & 0xF0) | (mem >> 4);
        let new_mem = mem.wrapping_shl(4) | (a & 0x0F);
        cpu.write_byte(cpu.hl, new_mem);
        cpu.set_a(new_a);
        cpu.set_f(nibble_flags(new_a, cpu.f()));
        18
    }

    fn rrd(cpu: &mut Z80) -> u32 {
        let a = cpu.a();
        let mem = cpu.read_byte(cpu.hl);
        let new_a = (a & 0xF0) | (mem & 0x0F);
        let new_mem = (a & 0x0F).wrapping_shl(4) | (mem >> 4);
        cpu.write_byte(cpu.hl, new_mem);
        cpu.set_a(new_a);
        cpu.set_f(nibble_flags(new_a, cpu.f()));
        18
    }

    fn nibble_flags(value: u8, old: u8) -> u8 {
        let mut flags = (old & FLAG_C) | (value & FLAG_UNDOC);
        if (value & 0x80) != 0 {
            flags |= FLAG_S;
        }
        if value == 0 {
            flags |= FLAG_Z;
        }
        if value.count_ones().is_multiple_of(2) {
            flags |= FLAG_PV;
        }
        flags
    }

    fn block_ld(cpu: &mut Z80, step: i16, repeat: bool) -> u32 {
        let byte = cpu.read_byte(cpu.hl);
        let de = cpu.de;
        cpu.write_byte(de, byte);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        cpu.de = cpu.de.wrapping_add_signed(step);
        cpu.bc = cpu.bc.wrapping_sub(1);
        let mut flags = cpu.f() & (FLAG_S | FLAG_Z | FLAG_C | FLAG_UNDOC);
        if cpu.bc != 0 {
            flags |= FLAG_PV;
        }
        cpu.set_f(flags);
        if repeat && cpu.bc != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_cp(cpu: &mut Z80, step: i16, repeat: bool) -> u32 {
        let value = cpu.read_byte(cpu.hl);
        let a = cpu.a();
        let result = a.wrapping_sub(value);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        cpu.bc = cpu.bc.wrapping_sub(1);
        let mut flags = cpu.f() & (FLAG_C | FLAG_UNDOC);
        if (result & 0x80) != 0 {
            flags |= FLAG_S;
        }
        if result == 0 {
            flags |= FLAG_Z;
        }
        if (a & 0x0F) < (value & 0x0F) {
            flags |= FLAG_H;
        }
        if cpu.bc != 0 {
            flags |= FLAG_PV;
        }
        flags |= FLAG_N;
        cpu.set_f(flags);
        if repeat && cpu.bc != 0 && (flags & FLAG_Z) == 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_in(cpu: &mut Z80, step: i16, repeat: bool) -> u32 {
        let port = cpu.bc;
        let value = cpu.read_port(port);
        let hl = cpu.hl;
        cpu.write_byte(hl, value);
        let b = cpu.reg(0).wrapping_sub(1);
        cpu.set_reg(0, b);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        block_io_flags(cpu, b);
        if repeat && b != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_out(cpu: &mut Z80, step: i16, repeat: bool) -> u32 {
        let hl = cpu.hl;
        let value = cpu.read_byte(hl);
        let b = cpu.reg(0).wrapping_sub(1);
        cpu.set_reg(0, b);
        let port = cpu.bc;
        cpu.write_port(port, value);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        block_io_flags(cpu, b);
        if repeat && b != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_io_flags(cpu: &mut Z80, b: u8) {
        let mut flags = cpu.f() & (FLAG_S | FLAG_H | FLAG_PV | FLAG_C | FLAG_UNDOC);
        if b == 0 {
            flags |= FLAG_Z;
        }
        cpu.set_f(flags | FLAG_N);
    }

    /// `DD` selects `IX`. A following `DD` or `FD` makes this prefix a 4-cycle `NOP`.
    pub(crate) fn dd(cpu: &mut Z80) -> u32 {
        prefixed(cpu, IndexReg::Ix)
    }

    /// `FD` selects `IY`. A following `DD` or `FD` makes this prefix a 4-cycle `NOP`.
    pub(crate) fn fd(cpu: &mut Z80) -> u32 {
        prefixed(cpu, IndexReg::Iy)
    }

    fn prefixed(cpu: &mut Z80, index: IndexReg) -> u32 {
        let opcode = cpu.read_byte(cpu.pc);
        if opcode == 0xDD || opcode == 0xFD {
            return 4;
        }
        cpu.pc = cpu.pc.wrapping_add(1);
        cpu.bump_r();
        execute_indexed(cpu, index, opcode)
    }

    fn execute_indexed(cpu: &mut Z80, index: IndexReg, opcode: u8) -> u32 {
        if let Some(cycles) = indexed_pair(cpu, index, opcode) {
            return cycles;
        }
        if (0x40..0x80).contains(&opcode) && opcode != 0x76 {
            return indexed_ld(cpu, index, opcode);
        }
        if (0x80..0xC0).contains(&opcode)
            && let Some(cycles) = indexed_alu(cpu, index, opcode)
        {
            return cycles;
        }
        if let Some(cycles) = indexed_control(cpu, index, opcode) {
            return cycles;
        }
        cpu.opcode = opcode;
        4 + PRIMARY[usize::from(opcode)](cpu)
    }

    fn indexed_pair(cpu: &mut Z80, index: IndexReg, opcode: u8) -> Option<u32> {
        match opcode {
            0x09 => {
                add_index(cpu, index, cpu.bc);
                Some(15)
            }
            0x19 => {
                add_index(cpu, index, cpu.de);
                Some(15)
            }
            0x29 => {
                let value = cpu.index(index);
                add_index(cpu, index, value);
                Some(15)
            }
            0x39 => {
                add_index(cpu, index, cpu.sp);
                Some(15)
            }
            0x21 => {
                let value = cpu.fetch_word();
                cpu.set_index(index, value);
                Some(14)
            }
            0x22 => {
                let address = cpu.fetch_word();
                let value = cpu.index(index);
                cpu.write_byte(address, value as u8);
                cpu.write_byte(address.wrapping_add(1), (value >> 8) as u8);
                cpu.wz = address.wrapping_add(1);
                Some(20)
            }
            0x2A => {
                let address = cpu.fetch_word();
                let low = cpu.read_byte(address);
                let high = cpu.read_byte(address.wrapping_add(1));
                cpu.set_index(index, u16::from(low) | (u16::from(high) << 8));
                cpu.wz = address.wrapping_add(1);
                Some(20)
            }
            0x23 => {
                let value = cpu.index(index).wrapping_add(1);
                cpu.set_index(index, value);
                Some(10)
            }
            0x2B => {
                let value = cpu.index(index).wrapping_sub(1);
                cpu.set_index(index, value);
                Some(10)
            }
            0x24 => {
                bump_half(cpu, index, true, false);
                Some(8)
            }
            0x25 => {
                bump_half(cpu, index, true, true);
                Some(8)
            }
            0x26 => {
                let value = cpu.fetch();
                cpu.set_index_half(index, true, value);
                Some(11)
            }
            0x2C => {
                bump_half(cpu, index, false, false);
                Some(8)
            }
            0x2D => {
                bump_half(cpu, index, false, true);
                Some(8)
            }
            0x2E => {
                let value = cpu.fetch();
                cpu.set_index_half(index, false, value);
                Some(11)
            }
            0x34 => {
                bump_indexed_mem(cpu, index, false);
                Some(23)
            }
            0x35 => {
                bump_indexed_mem(cpu, index, true);
                Some(23)
            }
            0x36 => {
                let address = cpu.index_address(index);
                let value = cpu.fetch();
                cpu.write_byte(address, value);
                Some(19)
            }
            _ => None,
        }
    }

    fn add_index(cpu: &mut Z80, index: IndexReg, value: u16) {
        let base = cpu.index(index);
        let sum = u32::from(base) + u32::from(value);
        let mut flags = cpu.f() & FLAG_SZPV_UNDOC;
        if (base & 0x0FFF) + (value & 0x0FFF) > 0x0FFF {
            flags |= FLAG_H;
        }
        if sum > 0xFFFF {
            flags |= FLAG_C;
        }
        cpu.set_index(index, sum as u16);
        cpu.set_f(flags);
    }

    fn bump_half(cpu: &mut Z80, index: IndexReg, high: bool, decrement: bool) {
        let old = cpu.index_half(index, high);
        let (result, flags) = if decrement {
            dec8(old, cpu.f())
        } else {
            inc8(old, cpu.f())
        };
        cpu.set_index_half(index, high, result);
        cpu.set_f(flags);
    }

    fn bump_indexed_mem(cpu: &mut Z80, index: IndexReg, decrement: bool) {
        let address = cpu.index_address(index);
        let old = cpu.read_byte(address);
        let (result, flags) = if decrement {
            dec8(old, cpu.f())
        } else {
            inc8(old, cpu.f())
        };
        cpu.write_byte(address, result);
        cpu.set_f(flags);
    }

    fn indexed_ld(cpu: &mut Z80, index: IndexReg, opcode: u8) -> u32 {
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        if y == 6 || z == 6 {
            let address = cpu.index_address(index);
            if y == 6 {
                let value = cpu.reg(z);
                cpu.write_byte(address, value);
            } else {
                let value = cpu.read_byte(address);
                cpu.set_reg(y, value);
            }
            19
        } else {
            let value = index_reg(cpu, index, z);
            set_index_reg(cpu, index, y, value);
            8
        }
    }

    fn index_reg(cpu: &Z80, index: IndexReg, reg: u8) -> u8 {
        match reg {
            4 => cpu.index_half(index, true),
            5 => cpu.index_half(index, false),
            _ => cpu.reg(reg),
        }
    }

    fn set_index_reg(cpu: &mut Z80, index: IndexReg, reg: u8, value: u8) {
        match reg {
            4 => cpu.set_index_half(index, true, value),
            5 => cpu.set_index_half(index, false, value),
            _ => cpu.set_reg(reg, value),
        }
    }

    fn indexed_alu(cpu: &mut Z80, index: IndexReg, opcode: u8) -> Option<u32> {
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let value = if z == 6 {
            let address = cpu.index_address(index);
            cpu.read_byte(address)
        } else if z == 4 || z == 5 {
            index_reg(cpu, index, z)
        } else {
            return None;
        };
        apply_alu(cpu, y, value);
        Some(if z == 6 { 19 } else { 8 })
    }

    fn indexed_control(cpu: &mut Z80, index: IndexReg, opcode: u8) -> Option<u32> {
        match opcode {
            0xCB => Some(indexed_cb(cpu, index)),
            0xE1 => {
                let value = cpu.pop_word();
                cpu.set_index(index, value);
                Some(14)
            }
            0xE3 => {
                exchange_index_stack(cpu, index);
                Some(23)
            }
            0xE5 => {
                let value = cpu.index(index);
                cpu.push_word(value);
                Some(15)
            }
            0xE9 => {
                let dest = cpu.index(index);
                cpu.wz = dest;
                cpu.pc = dest;
                Some(8)
            }
            0xEB => {
                let value = cpu.index(index);
                cpu.set_index(index, cpu.de);
                cpu.de = value;
                Some(8)
            }
            0xED => Some(4 + ed(cpu)),
            0xF9 => {
                cpu.sp = cpu.index(index);
                Some(10)
            }
            _ => None,
        }
    }

    fn exchange_index_stack(cpu: &mut Z80, index: IndexReg) {
        let sp = cpu.sp;
        let low = cpu.read_byte(sp);
        let high = cpu.read_byte(sp.wrapping_add(1));
        let stacked = u16::from(low) | (u16::from(high) << 8);
        cpu.wz = sp.wrapping_add(1);
        let value = cpu.index(index);
        cpu.write_byte(sp, value as u8);
        cpu.write_byte(sp.wrapping_add(1), (value >> 8) as u8);
        cpu.set_index(index, stacked);
    }

    fn indexed_cb(cpu: &mut Z80, index: IndexReg) -> u32 {
        let address = cpu.index_address(index);
        let opcode = cpu.fetch();
        cpu.bump_r();
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let value = cpu.read_byte(address);
        match x {
            0 => {
                let (result, flags) = shift(y, value, cpu.f());
                cpu.write_byte(address, result);
                cpu.set_f(flags);
                if z != 6 {
                    cpu.set_reg(z, result);
                }
                23
            }
            1 => {
                cpu.set_f(bit_flags(y, value, cpu.f(), true, address));
                20
            }
            2 => {
                let result = value & !(1u8 << y);
                write_indexed_result(cpu, address, z, result);
                23
            }
            _ => {
                let result = value | (1u8 << y);
                write_indexed_result(cpu, address, z, result);
                23
            }
        }
    }

    fn write_indexed_result(cpu: &mut Z80, address: u16, reg: u8, result: u8) {
        cpu.write_byte(address, result);
        if reg != 6 {
            cpu.set_reg(reg, result);
        }
    }

    const fn table() -> [Handler; 256] {
        let mut handlers = [primary_stub as Handler; 256];
        handlers[0x00] = nop;
        handlers[0x76] = halt;
        let mut opcode = 1u8;
        while opcode < 0x40 {
            let branch = opcode == 0x10
                || opcode == 0x18
                || opcode == 0x20
                || opcode == 0x28
                || opcode == 0x30
                || opcode == 0x38;
            if !branch {
                handlers[opcode as usize] = loads_and_pairs;
            }
            opcode += 1;
        }
        opcode = 0x40;
        while opcode < 0x80 {
            if opcode != 0x76 {
                handlers[opcode as usize] = ld_r_r;
            }
            opcode += 1;
        }
        opcode = 0x80;
        while opcode < 0xC0 {
            handlers[opcode as usize] = alu_a;
            opcode += 1;
        }
        let mut slot = 0u16;
        while slot < 256 {
            if is_control(slot as u8) {
                handlers[slot as usize] = control;
            }
            slot += 1;
        }
        handlers[0xC6] = alu_immediate;
        handlers[0xCE] = alu_immediate;
        handlers[0xD3] = out_n_a;
        handlers[0xD6] = alu_immediate;
        handlers[0xD9] = exx;
        handlers[0xDB] = in_a_n;
        handlers[0xDE] = alu_immediate;
        handlers[0xE3] = ex_sp_hl;
        handlers[0xE6] = alu_immediate;
        handlers[0xEB] = ex_de_hl;
        handlers[0xEE] = alu_immediate;
        handlers[0xF6] = alu_immediate;
        handlers[0xF9] = ld_sp_hl;
        handlers[0xFE] = alu_immediate;
        handlers[0xCB] = cb;
        handlers[0xDD] = dd;
        handlers[0xED] = ed;
        handlers[0xF3] = di;
        handlers[0xFB] = ei;
        handlers[0xFD] = fd;
        handlers
    }

    pub(crate) static PRIMARY: [Handler; 256] = table();
}

#[cfg(test)]
mod tests {
    use super::Z80;
    use crate::{Bus, Cpu, Device, PortDevice};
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
    fn nop_and_an_immediate_add_increment_r_through_the_cache() {
        let mut memory = Flat::new(0x400, false);
        memory.data[0] = 0x00;
        memory.data[1] = 0xC6;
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

        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x0403);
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
    fn halt_fetches_the_byte_at_pc_and_leaves_pc() {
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
        assert_eq!(seen.borrow().as_slice(), &[0, 1]);
    }

    #[test]
    fn a_halted_step_executes_nop_instead_of_the_next_opcode() {
        let (mut cpu, _, cycles) = step_bytes(&[0x76, 0x3C], |cpu| {
            cpu.af = 0x1000;
            cpu.r = 0xFF;
        });
        assert_eq!(cycles, 4);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 1);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "R"), 0x80);

        assert_eq!(cpu.step(), 4);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 1);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0);
        assert_eq!(value(&cpu, "R"), 0x81);
    }

    fn reg_byte(index: u8, bc: u16, de: u16, hl: u16, a: u8, mem: u8) -> u8 {
        match index {
            0 => (bc >> 8) as u8,
            1 => bc as u8,
            2 => (de >> 8) as u8,
            3 => de as u8,
            4 => (hl >> 8) as u8,
            5 => hl as u8,
            6 => mem,
            _ => a,
        }
    }

    #[test]
    fn ld_r_r_copies_the_source_and_halt_is_not_a_load() {
        let bc = 0x1021u16;
        let de = 0x3243u16;
        let hl = 0x0250u16;
        let a = 0x87u8;
        let mem = 0x65u8;
        let f = 0xD7u8;

        for opcode in 0x40u8..=0x7F {
            if opcode == 0x76 {
                continue;
            }
            let y = (opcode >> 3) & 7;
            let z = opcode & 7;
            let source = reg_byte(z, bc, de, hl, a, mem);
            let (mut bc2, mut de2, mut hl2, mut a2, mut mem2) = (bc, de, hl, a, mem);
            match y {
                0 => bc2 = (bc2 & 0x00FF) | (u16::from(source) << 8),
                1 => bc2 = (bc2 & 0xFF00) | u16::from(source),
                2 => de2 = (de2 & 0x00FF) | (u16::from(source) << 8),
                3 => de2 = (de2 & 0xFF00) | u16::from(source),
                4 => hl2 = (hl2 & 0x00FF) | (u16::from(source) << 8),
                5 => hl2 = (hl2 & 0xFF00) | u16::from(source),
                6 => mem2 = source,
                _ => a2 = source,
            }
            let (cpu, bus, cycles) = step_bytes(&[opcode], |cpu| {
                cpu.bc = bc;
                cpu.de = de;
                cpu.hl = hl;
                cpu.af = (u16::from(a) << 8) | u16::from(f);
                cpu.sp = 0x1111;
                cpu.ix = 0x2222;
                cpu.iy = 0x3333;
                cpu.write_byte(hl, mem);
            });
            let expected = if y == 6 || z == 6 { 7 } else { 4 };
            assert_eq!(cycles, expected, "{opcode:#04x}");
            assert_eq!(cpu.pc, 1, "{opcode:#04x}");
            assert!(!cpu.halted(), "{opcode:#04x}");
            assert_eq!(cpu.bc, bc2, "{opcode:#04x}");
            assert_eq!(cpu.de, de2, "{opcode:#04x}");
            assert_eq!(cpu.hl, hl2, "{opcode:#04x}");
            assert_eq!(cpu.af, (u16::from(a2) << 8) | u16::from(f), "{opcode:#04x}");
            assert_eq!(cpu.sp, 0x1111, "{opcode:#04x}");
            assert_eq!(cpu.ix, 0x2222, "{opcode:#04x}");
            assert_eq!(cpu.iy, 0x3333, "{opcode:#04x}");
            assert_eq!(bus.borrow_mut().read(hl), mem2, "{opcode:#04x}");
            assert_eq!(value(&cpu, "R"), 1, "{opcode:#04x}");
        }

        let (cpu, bus, cycles) = step_bytes(&[0x76], |cpu| {
            cpu.hl = hl;
            cpu.af = (u16::from(a) << 8) | u16::from(f);
            cpu.write_byte(hl, mem);
        });
        assert_eq!(cycles, 4);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 1);
        assert_eq!(cpu.hl, hl);
        assert_eq!(cpu.af, (u16::from(a) << 8) | u16::from(f));
        assert_eq!(bus.borrow_mut().read(hl), mem);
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
            } else if (0x01..0x40).contains(&opcode)
                && !matches!(opcode, 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38)
            {
                dispatch::loads_and_pairs
            } else if (0x40..0x80).contains(&opcode) && opcode != 0x76 {
                dispatch::ld_r_r
            } else if (0x80..0xC0).contains(&opcode) {
                dispatch::alu_a
            } else if opcode == 0xCB {
                dispatch::cb
            } else if opcode == 0xDD {
                dispatch::dd
            } else if opcode == 0xED {
                dispatch::ed
            } else if opcode == 0xF3 {
                dispatch::di
            } else if opcode == 0xFB {
                dispatch::ei
            } else if opcode == 0xFD {
                dispatch::fd
            } else if matches!(
                opcode,
                0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE
            ) {
                dispatch::alu_immediate
            } else if opcode == 0xD3 {
                dispatch::out_n_a
            } else if opcode == 0xD9 {
                dispatch::exx
            } else if opcode == 0xDB {
                dispatch::in_a_n
            } else if opcode == 0xE3 {
                dispatch::ex_sp_hl
            } else if opcode == 0xEB {
                dispatch::ex_de_hl
            } else if opcode == 0xF9 {
                dispatch::ld_sp_hl
            } else if dispatch::is_control(opcode as u8) {
                dispatch::control
            } else {
                panic!("opcode {opcode:#04x} has no handler");
            };
            assert!(fn_addr_eq(handler, expected), "{opcode:#04x}");
            assert!(
                !fn_addr_eq(handler, dispatch::primary_stub as Handler),
                "{opcode:#04x}"
            );

            let single_byte = fn_addr_eq(handler, dispatch::nop as Handler)
                || fn_addr_eq(handler, dispatch::halt as Handler);
            if !single_byte {
                continue;
            }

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

    fn step_bytes(bytes: &[u8], prepare: impl FnOnce(&mut Z80)) -> (Z80, Rc<RefCell<Bus>>, u32) {
        let mut memory = crate::Memory::new(0x400, false);
        memory.load(0, bytes);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x0400, memory)
            .unwrap();
        let mut cpu = Z80::new();
        cpu.set_bus(Rc::clone(&bus));
        prepare(&mut cpu);
        let cycles = cpu.step();
        (cpu, bus, cycles)
    }

    fn cycles_of(opcode: u8) -> u32 {
        match opcode {
            0x34 | 0x35 => 11,
            0x36 => 10,
            0x22 | 0x2A => 16,
            0x32 | 0x3A => 13,
            0x01 | 0x11 | 0x21 | 0x31 => 10,
            0x09 | 0x19 | 0x29 | 0x39 => 11,
            0x02 | 0x0A | 0x12 | 0x1A => 7,
            0x03 | 0x0B | 0x13 | 0x1B | 0x23 | 0x2B | 0x33 | 0x3B => 6,
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x3E => 7,
            _ => 4,
        }
    }

    fn length_of(opcode: u8) -> u16 {
        match opcode {
            0x01 | 0x11 | 0x21 | 0x31 | 0x22 | 0x2A | 0x32 | 0x3A => 3,
            0x06 | 0x0E | 0x16 | 0x1E | 0x26 | 0x2E | 0x36 | 0x3E => 2,
            _ => 1,
        }
    }

    #[test]
    fn every_load_and_pair_opcode_reports_its_cycles() {
        for opcode in 0x01u16..=0x3F {
            if matches!(opcode, 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38) {
                continue;
            }
            let opcode = opcode as u8;
            let (cpu, _, cycles) = step_bytes(&[opcode, 0, 0], |_| {});
            assert_eq!(cycles, cycles_of(opcode), "{opcode:#04x}");
            assert_eq!(cpu.pc, length_of(opcode), "{opcode:#04x}");
            assert_eq!(value(&cpu, "R"), 1, "{opcode:#04x}");
        }
    }

    #[test]
    fn immediate_and_indirect_loads_write_the_named_location() {
        let (cpu, _, cycles) = step_bytes(&[0x01, 0x34, 0x12], |cpu| {
            cpu.af = 0x00D7;
            cpu.r = 0xFF;
        });
        assert_eq!(cycles, 10);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(cpu.af, 0x00D7);
        assert_eq!(value(&cpu, "R"), 0x80);
        assert_eq!(cpu.pc, 3);

        let (cpu, _, cycles) = step_bytes(&[0x11, 0x78, 0x56], |_| {});
        assert_eq!(cycles, 10);
        assert_eq!(cpu.de, 0x5678);

        let (cpu, _, _) = step_bytes(&[0x21, 0xBC, 0x9A], |_| {});
        assert_eq!(cpu.hl, 0x9ABC);

        let (cpu, _, cycles) = step_bytes(&[0x31, 0x00, 0x40], |_| {});
        assert_eq!(cycles, 10);
        assert_eq!(cpu.sp, 0x4000);

        let loads = [
            (0x06u8, 0x12u8, "BC", 0x1200u16),
            (0x0E, 0x34, "BC", 0x0034),
            (0x16, 0x56, "DE", 0x5600),
            (0x1E, 0x78, "DE", 0x0078),
            (0x26, 0x9A, "HL", 0x9A00),
            (0x2E, 0xBC, "HL", 0x00BC),
            (0x3E, 0xDE, "A", 0x00DE),
        ];
        for (opcode, immediate, name, expected) in loads {
            let (cpu, _, cycles) = step_bytes(&[opcode, immediate], |cpu| cpu.af = 0x00D7);
            assert_eq!(cycles, 7, "{opcode:#04x}");
            assert_eq!(value(&cpu, name), expected, "{opcode:#04x}");
            assert_eq!(value(&cpu, "F"), 0xD7, "{opcode:#04x}");
        }

        let (cpu, bus, cycles) = step_bytes(&[0x02], |cpu| {
            cpu.bc = 0x0100;
            cpu.af = 0xAB00;
        });
        assert_eq!(cycles, 7);
        assert_eq!(bus.borrow_mut().read(0x0100), 0xAB);
        assert_eq!(cpu.af, 0xAB00);

        let (cpu, _, cycles) = step_bytes(&[0x0A], |cpu| {
            cpu.bc = 0x0100;
            cpu.write_byte(0x0100, 0xAB);
            cpu.af = 0x00D7;
        });
        assert_eq!(cycles, 7);
        assert_eq!(value(&cpu, "A"), 0xAB);
        assert_eq!(value(&cpu, "F"), 0xD7);

        let (_, bus, _) = step_bytes(&[0x12], |cpu| {
            cpu.de = 0x0110;
            cpu.af = 0x7700;
        });
        assert_eq!(bus.borrow_mut().read(0x0110), 0x77);

        let (cpu, _, _) = step_bytes(&[0x1A], |cpu| {
            cpu.de = 0x0110;
            cpu.write_byte(0x0110, 0x77);
        });
        assert_eq!(value(&cpu, "A"), 0x77);

        let (cpu, bus, cycles) = step_bytes(&[0x22, 0x00, 0x02], |cpu| cpu.hl = 0xBEEF);
        assert_eq!(cycles, 16);
        assert_eq!(bus.borrow_mut().read(0x0200), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x0201), 0xBE);
        assert_eq!(cpu.pc, 3);

        let (cpu, _, cycles) = step_bytes(&[0x2A, 0x00, 0x02], |cpu| {
            cpu.write_byte(0x0200, 0xEF);
            cpu.write_byte(0x0201, 0xBE);
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.hl, 0xBEEF);

        let (_, bus, cycles) = step_bytes(&[0x32, 0x20, 0x01], |cpu| cpu.af = 0xEF00);
        assert_eq!(cycles, 13);
        assert_eq!(bus.borrow_mut().read(0x0120), 0xEF);

        let (cpu, _, cycles) = step_bytes(&[0x3A, 0x20, 0x01], |cpu| {
            cpu.write_byte(0x0120, 0xEF);
            cpu.af = 0x00D7;
        });
        assert_eq!(cycles, 13);
        assert_eq!(value(&cpu, "A"), 0xEF);
        assert_eq!(value(&cpu, "F"), 0xD7);

        let (cpu, bus, cycles) = step_bytes(&[0x36, 0x5A], |cpu| {
            cpu.hl = 0x0130;
            cpu.af = 0x00D7;
        });
        assert_eq!(cycles, 10);
        assert_eq!(bus.borrow_mut().read(0x0130), 0x5A);
        assert_eq!(cpu.hl, 0x0130);
        assert_eq!(cpu.af, 0x00D7);
    }

    #[test]
    fn inc_and_dec_update_eight_bit_flags_and_leave_pairs_alone() {
        let regs = [
            (0x04u8, "BC", 0x0000u16, 0x0100u16),
            (0x0C, "BC", 0x0000, 0x0001),
            (0x14, "DE", 0x0000, 0x0100),
            (0x1C, "DE", 0x0000, 0x0001),
            (0x24, "HL", 0x0000, 0x0100),
            (0x2C, "HL", 0x0000, 0x0001),
            (0x05, "BC", 0x0100, 0x0000),
            (0x0D, "BC", 0x0001, 0x0000),
            (0x15, "DE", 0x0100, 0x0000),
            (0x1D, "DE", 0x0001, 0x0000),
            (0x25, "HL", 0x0100, 0x0000),
            (0x2D, "HL", 0x0001, 0x0000),
        ];
        for (opcode, name, before, after) in regs {
            let (cpu, _, cycles) = step_bytes(&[opcode], |cpu| {
                match name {
                    "BC" => cpu.bc = before,
                    "DE" => cpu.de = before,
                    _ => cpu.hl = before,
                }
                cpu.af = 0x0029;
            });
            assert_eq!(cycles, 4, "{opcode:#04x}");
            assert_eq!(value(&cpu, name), after, "{opcode:#04x}");
        }

        let (cpu, _, _) = step_bytes(&[0x3C], |cpu| cpu.af = 0x7F29);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x95);

        let (cpu, _, _) = step_bytes(&[0x3C], |cpu| cpu.af = 0xFF29);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x51);

        let (cpu, _, _) = step_bytes(&[0x3D], |cpu| cpu.af = 0x8029);
        assert_eq!(value(&cpu, "A"), 0x7F);
        assert_eq!(value(&cpu, "F"), 0x3F);

        let (cpu, _, _) = step_bytes(&[0x3D], |cpu| cpu.af = 0x0029);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "F"), 0xBB);

        let (cpu, bus, cycles) = step_bytes(&[0x34], |cpu| {
            cpu.hl = 0x0140;
            cpu.af = 0x0029;
            cpu.write_byte(0x0140, 0x7F);
        });
        assert_eq!(cycles, 11);
        assert_eq!(bus.borrow_mut().read(0x0140), 0x80);
        assert_eq!(value(&cpu, "F"), 0x95);

        let (cpu, bus, cycles) = step_bytes(&[0x35], |cpu| {
            cpu.hl = 0x0140;
            cpu.af = 0x0029;
            cpu.write_byte(0x0140, 0x80);
        });
        assert_eq!(cycles, 11);
        assert_eq!(bus.borrow_mut().read(0x0140), 0x7F);
        assert_eq!(value(&cpu, "F"), 0x3F);

        let pairs = [
            (0x03u8, "BC", 0xFFFFu16, 0x0000u16),
            (0x0B, "BC", 0x0000, 0xFFFF),
            (0x13, "DE", 0x00FF, 0x0100),
            (0x1B, "DE", 0x0100, 0x00FF),
            (0x23, "HL", 0x1234, 0x1235),
            (0x2B, "HL", 0x1234, 0x1233),
            (0x33, "SP", 0xFFFF, 0x0000),
            (0x3B, "SP", 0x0000, 0xFFFF),
        ];
        for (opcode, name, before, after) in pairs {
            let (cpu, _, cycles) = step_bytes(&[opcode], |cpu| {
                match name {
                    "BC" => cpu.bc = before,
                    "DE" => cpu.de = before,
                    "HL" => cpu.hl = before,
                    _ => cpu.sp = before,
                }
                cpu.af = 0x00FF;
            });
            assert_eq!(cycles, 6, "{opcode:#04x}");
            assert_eq!(value(&cpu, name), after, "{opcode:#04x}");
            assert_eq!(value(&cpu, "F"), 0xFF, "{opcode:#04x}");
        }
    }

    #[test]
    fn add_hl_sets_half_carry_and_carry_and_clears_n() {
        let (cpu, _, cycles) = step_bytes(&[0x09], |cpu| {
            cpu.hl = 0x0FFF;
            cpu.bc = 0x0001;
            cpu.af = 0x00EC;
        });
        assert_eq!(cycles, 11);
        assert_eq!(cpu.hl, 0x1000);
        assert_eq!(value(&cpu, "F"), 0xFC);

        let (cpu, _, _) = step_bytes(&[0x29], |cpu| {
            cpu.hl = 0x8000;
            cpu.af = 0x0028;
        });
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x29);

        let (cpu, _, _) = step_bytes(&[0x19], |cpu| {
            cpu.hl = 0x0001;
            cpu.de = 0x0002;
            cpu.af = 0x00C0;
        });
        assert_eq!(cpu.hl, 0x0003);
        assert_eq!(value(&cpu, "F"), 0xC0);

        let (cpu, _, _) = step_bytes(&[0x39], |cpu| {
            cpu.hl = 0x0010;
            cpu.sp = 0x0020;
            cpu.af = 0x00FF;
        });
        assert_eq!(cpu.hl, 0x0030);
        assert_eq!(value(&cpu, "F"), 0xEC);
    }

    #[test]
    fn exchange_af_swaps_the_accumulator_and_flags() {
        let (cpu, _, cycles) = step_bytes(&[0x08], |cpu| {
            cpu.af = 0x1234;
            cpu.af_alt = 0xABCD;
            cpu.bc = 0x1111;
        });
        assert_eq!(cycles, 4);
        assert_eq!(cpu.af, 0xABCD);
        assert_eq!(cpu.af_alt, 0x1234);
        assert_eq!(cpu.bc, 0x1111);

        let (mut cpu, _, _) = step_bytes(&[0x08, 0x08], |cpu| {
            cpu.af = 0x1234;
            cpu.af_alt = 0xABCD;
        });
        assert_eq!(cpu.af, 0xABCD);
        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.af, 0x1234);
        assert_eq!(cpu.af_alt, 0xABCD);
    }

    #[test]
    fn rotates_complement_and_carry_follow_the_accumulator() {
        let (cpu, _, cycles) = step_bytes(&[0x07], |cpu| cpu.af = 0x81FF);
        assert_eq!(cycles, 4);
        assert_eq!(value(&cpu, "A"), 0x03);
        assert_eq!(value(&cpu, "F"), 0xC5);

        let (cpu, _, _) = step_bytes(&[0x0F], |cpu| cpu.af = 0x8100);
        assert_eq!(value(&cpu, "A"), 0xC0);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x17], |cpu| cpu.af = 0x8001);
        assert_eq!(value(&cpu, "A"), 0x01);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x1F], |cpu| cpu.af = 0x0101);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x1F], |cpu| cpu.af = 0x0100);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x2F], |cpu| cpu.af = 0x0F01);
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "F"), 0x33);

        let (cpu, _, _) = step_bytes(&[0x37], |cpu| cpu.af = 0x5512);
        assert_eq!(value(&cpu, "A"), 0x55);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x37], |cpu| cpu.af = 0x00FF);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0xC5);

        let (cpu, _, _) = step_bytes(&[0x3F], |cpu| cpu.af = 0x0001);
        assert_eq!(value(&cpu, "F"), 0x10);

        let (cpu, _, _) = step_bytes(&[0x3F], |cpu| cpu.af = 0x0028);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = step_bytes(&[0x3F], |cpu| cpu.af = 0x00FF);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0xD4);
    }

    #[test]
    fn daa_adjusts_after_add_and_subtract() {
        let (cpu, _, cycles) = step_bytes(&[0x27], |cpu| cpu.af = 0x3C00);
        assert_eq!(cycles, 4);
        assert_eq!(value(&cpu, "A"), 0x42);
        assert_eq!(value(&cpu, "F"), 0x14);

        let (cpu, _, _) = step_bytes(&[0x27], |cpu| cpu.af = 0x3C28);
        assert_eq!(value(&cpu, "A"), 0x42);
        assert_eq!(value(&cpu, "F"), 0x14);

        let (cpu, _, _) = step_bytes(&[0x27], |cpu| cpu.af = 0x9A00);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x55);

        let (cpu, _, _) = step_bytes(&[0x27], |cpu| cpu.af = 0x9900);
        assert_eq!(value(&cpu, "A"), 0x99);
        assert_eq!(value(&cpu, "F"), 0x8C);

        let (cpu, _, _) = step_bytes(&[0x27], |cpu| cpu.af = 0x0013);
        assert_eq!(value(&cpu, "A"), 0x9A);
        assert_eq!(value(&cpu, "F"), 0x9F);
    }

    #[test]
    fn every_alu_opcode_reports_its_cycles() {
        for opcode in 0x80u8..=0xBF {
            let (cpu, _, cycles) = step_bytes(&[opcode], |_| {});
            let expected = if opcode & 7 == 6 { 7 } else { 4 };
            assert_eq!(cycles, expected, "{opcode:#04x}");
            assert_eq!(cpu.pc, 1, "{opcode:#04x}");
            assert!(!cpu.halted(), "{opcode:#04x}");
            assert_eq!(value(&cpu, "R"), 1, "{opcode:#04x}");
        }
    }

    #[test]
    fn alu_on_each_register_uses_that_operand() {
        let operands = [
            (0x80u8, 0x1100u16, 0u16, 0u16, 0x11u16, 0u16, 4u32),
            (0x81, 0x0011, 0, 0, 0x11, 0, 4),
            (0x82, 0, 0x1100, 0, 0x11, 0, 4),
            (0x83, 0, 0x0011, 0, 0x11, 0, 4),
            (0x84, 0, 0, 0x1100, 0x11, 0, 4),
            (0x85, 0, 0, 0x0011, 0x11, 0, 4),
            (0x87, 0, 0, 0, 0x00, 0x40, 4),
        ];
        for (opcode, bc, de, hl, expected_a, flags, cycles_expected) in operands {
            let (cpu, _, cycles) = step_bytes(&[opcode], |cpu| {
                cpu.bc = bc;
                cpu.de = de;
                cpu.hl = hl;
            });
            assert_eq!(cycles, cycles_expected, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), expected_a, "{opcode:#04x}");
            assert_eq!(value(&cpu, "F"), flags, "{opcode:#04x}");
        }

        let (cpu, _, cycles) = step_bytes(&[0x86], |cpu| {
            cpu.hl = 0x0200;
            cpu.write_byte(0x0200, 0x11);
        });
        assert_eq!(cycles, 7);
        assert_eq!(value(&cpu, "A"), 0x11);
        assert_eq!(value(&cpu, "F"), 0);
    }

    #[test]
    fn alu_flags_follow_add_subtract_and_logic() {
        let (cpu, _, _) = step_bytes(&[0x80], |cpu| {
            cpu.af = 0x0F28;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0x10);
        assert_eq!(cpu.bc, 0x0100);

        let (cpu, _, _) = step_bytes(&[0x80], |cpu| {
            cpu.af = 0xFF00;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x51);

        let (cpu, _, _) = step_bytes(&[0x80], |cpu| {
            cpu.af = 0x7F00;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x94);

        let (cpu, _, _) = step_bytes(&[0x87], |cpu| cpu.af = 0x8000);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x45);

        let (cpu, _, _) = step_bytes(&[0x88], |cpu| {
            cpu.af = 0x0F00;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0x10);

        let (cpu, _, _) = step_bytes(&[0x88], |cpu| {
            cpu.af = 0x0F01;
        });
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0x10);

        let (cpu, _, _) = step_bytes(&[0x88], |cpu| cpu.af = 0xFF01);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x51);

        let (cpu, _, _) = step_bytes(&[0x88], |cpu| cpu.af = 0x7F01);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x94);

        let (cpu, _, _) = step_bytes(&[0x90], |cpu| {
            cpu.af = 0x1028;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "F"), 0x1A);

        let (cpu, _, _) = step_bytes(&[0x90], |cpu| {
            cpu.af = 0x0000;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "F"), 0xBB);

        let (cpu, _, _) = step_bytes(&[0x90], |cpu| {
            cpu.af = 0x8000;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x7F);
        assert_eq!(value(&cpu, "F"), 0x3E);

        let (cpu, _, _) = step_bytes(&[0x98], |cpu| {
            cpu.af = 0x1000;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "F"), 0x1A);

        let (cpu, _, _) = step_bytes(&[0x98], |cpu| {
            cpu.af = 0x1001;
        });
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "F"), 0x1A);

        let (cpu, _, _) = step_bytes(&[0x98], |cpu| cpu.af = 0x0001);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "F"), 0xBB);

        let (cpu, _, _) = step_bytes(&[0x98], |cpu| cpu.af = 0x8001);
        assert_eq!(value(&cpu, "A"), 0x7F);
        assert_eq!(value(&cpu, "F"), 0x3E);

        let (cpu, _, _) = step_bytes(&[0xA0], |cpu| {
            cpu.af = 0xF028;
            cpu.bc = 0x0F00;
        });
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x54);

        let (cpu, _, _) = step_bytes(&[0xA0], |cpu| {
            cpu.af = 0xFF01;
            cpu.bc = 0x0F00;
        });
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "F"), 0x1C);

        let (cpu, _, _) = step_bytes(&[0xA0], |cpu| {
            cpu.af = 0x8000;
            cpu.bc = 0x8000;
        });
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x90);

        let (cpu, _, _) = step_bytes(&[0xA8], |cpu| {
            cpu.af = 0xFFFF;
            cpu.bc = 0x0F00;
        });
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "F"), 0xA4);

        let (cpu, _, _) = step_bytes(&[0xA8], |cpu| {
            cpu.af = 0x5500;
            cpu.bc = 0x5500;
        });
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x44);

        let (cpu, _, _) = step_bytes(&[0xB0], |cpu| cpu.af = 0x0013);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x44);

        let (cpu, _, _) = step_bytes(&[0xB0], |cpu| {
            cpu.af = 0x0100;
            cpu.bc = 0x0200;
        });
        assert_eq!(value(&cpu, "A"), 0x03);
        assert_eq!(value(&cpu, "F"), 0x04);

        let (cpu, _, _) = step_bytes(&[0xB8], |cpu| {
            cpu.af = 0x1028;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0x12);
        assert_eq!(cpu.bc, 0x0100);

        let (cpu, _, _) = step_bytes(&[0xB8], |cpu| {
            cpu.af = 0x0000;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x93);

        let (cpu, _, _) = step_bytes(&[0xB8], |cpu| {
            cpu.af = 0x8000;
            cpu.bc = 0x0100;
        });
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x16);

        let (cpu, bus, cycles) = step_bytes(&[0xBE], |cpu| {
            cpu.af = 0x1028;
            cpu.hl = 0x0210;
            cpu.write_byte(0x0210, 0x01);
        });
        assert_eq!(cycles, 7);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "F"), 0x12);
        assert_eq!(bus.borrow_mut().read(0x0210), 0x01);
    }

    fn flag_byte(cond: u8, met: bool) -> u8 {
        let mask = match cond {
            0 | 1 => 0x40,
            2 | 3 => 0x01,
            4 | 5 => 0x04,
            _ => 0x80,
        };
        if met == (cond & 1 == 1) { mask } else { 0 }
    }

    #[test]
    fn jr_and_djnz_consume_the_displacement() {
        let (cpu, _, cycles) = step_bytes(&[0x18, 0x05], |_| {});
        assert_eq!(cycles, 12);
        assert_eq!(cpu.pc, 7);

        let (cpu, _, cycles) = step_bytes(&[0x18, 0xFE], |cpu| cpu.r = 0xFF);
        assert_eq!(cycles, 12);
        assert_eq!(cpu.pc, 0);
        assert_eq!(value(&cpu, "R"), 0x80);

        for (opcode, cond) in [(0x20u8, 0u8), (0x28, 1), (0x30, 2), (0x38, 3)] {
            for met in [true, false] {
                let (cpu, _, cycles) = step_bytes(&[opcode, 0x05], |cpu| {
                    cpu.af = u16::from(flag_byte(cond, met));
                });
                assert_eq!(cycles, if met { 12 } else { 7 }, "{opcode:#04x} {met}");
                assert_eq!(cpu.pc, if met { 7 } else { 2 }, "{opcode:#04x} {met}");
            }
        }

        let (mut cpu, _, cycles) = step_bytes(&[0x10, 0xFE], |cpu| {
            cpu.bc = 0x0200;
            cpu.af = 0x00FF;
        });
        assert_eq!(cycles, 13);
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.bc, 0x0100);
        assert_eq!(value(&cpu, "F"), 0xFF);
        assert_eq!(cpu.step(), 8);
        assert_eq!(cpu.pc, 2);
        assert_eq!(cpu.bc, 0);
        assert_eq!(value(&cpu, "F"), 0xFF);
    }

    #[test]
    fn jumps_calls_and_returns_follow_the_condition() {
        let (cpu, _, cycles) = step_bytes(&[0xC3, 0x50, 0x01], |cpu| cpu.r = 0xFF);
        assert_eq!(cycles, 10);
        assert_eq!(cpu.pc, 0x0150);
        assert_eq!(value(&cpu, "R"), 0x80);

        let (cpu, _, cycles) = step_bytes(&[0xE9], |cpu| cpu.hl = 0x0220);
        assert_eq!(cycles, 4);
        assert_eq!(cpu.pc, 0x0220);
        assert_eq!(cpu.hl, 0x0220);

        let (cpu, bus, cycles) = step_bytes(&[0xCD, 0x50, 0x01], |cpu| cpu.sp = 0x0300);
        assert_eq!(cycles, 17);
        assert_eq!(cpu.pc, 0x0150);
        assert_eq!(cpu.sp, 0x02FE);
        assert_eq!(bus.borrow_mut().read(0x02FE), 0x03);
        assert_eq!(bus.borrow_mut().read(0x02FF), 0x00);

        let (cpu, _, cycles) = step_bytes(&[0xC9], |cpu| {
            cpu.sp = 0x0300;
            cpu.write_byte(0x0300, 0x50);
            cpu.write_byte(0x0301, 0x01);
        });
        assert_eq!(cycles, 10);
        assert_eq!(cpu.pc, 0x0150);
        assert_eq!(cpu.sp, 0x0302);

        for cond in 0u8..8 {
            let flags = |met| u16::from(flag_byte(cond, met));
            let jp = 0xC2 + cond * 8;
            for met in [true, false] {
                let (cpu, _, cycles) = step_bytes(&[jp, 0x50, 0x01], |cpu| cpu.af = flags(met));
                assert_eq!(cycles, 10, "{jp:#04x} {met}");
                assert_eq!(cpu.pc, if met { 0x0150 } else { 3 }, "{jp:#04x} {met}");
            }

            let ret = 0xC0 + cond * 8;
            for met in [true, false] {
                let (cpu, _, cycles) = step_bytes(&[ret], |cpu| {
                    cpu.af = flags(met);
                    cpu.sp = 0x0300;
                    cpu.write_byte(0x0300, 0x50);
                    cpu.write_byte(0x0301, 0x01);
                });
                if met {
                    assert_eq!(cycles, 11, "{ret:#04x}");
                    assert_eq!(cpu.pc, 0x0150, "{ret:#04x}");
                    assert_eq!(cpu.sp, 0x0302, "{ret:#04x}");
                } else {
                    assert_eq!(cycles, 5, "{ret:#04x}");
                    assert_eq!(cpu.pc, 1, "{ret:#04x}");
                    assert_eq!(cpu.sp, 0x0300, "{ret:#04x}");
                }
            }

            let call = 0xC4 + cond * 8;
            for met in [true, false] {
                let (cpu, bus, cycles) = step_bytes(&[call, 0x50, 0x01], |cpu| {
                    cpu.af = flags(met);
                    cpu.sp = 0x0300;
                });
                if met {
                    assert_eq!(cycles, 17, "{call:#04x}");
                    assert_eq!(cpu.pc, 0x0150, "{call:#04x}");
                    assert_eq!(cpu.sp, 0x02FE, "{call:#04x}");
                    assert_eq!(bus.borrow_mut().read(0x02FE), 0x03, "{call:#04x}");
                    assert_eq!(bus.borrow_mut().read(0x02FF), 0x00, "{call:#04x}");
                } else {
                    assert_eq!(cycles, 10, "{call:#04x}");
                    assert_eq!(cpu.pc, 3, "{call:#04x}");
                    assert_eq!(cpu.sp, 0x0300, "{call:#04x}");
                }
            }
        }
    }

    #[test]
    fn rst_pushes_the_next_pc_and_push_pop_round_trip() {
        for opcode in [0xC7u8, 0xCF, 0xD7, 0xDF, 0xE7, 0xEF, 0xF7, 0xFF] {
            let (cpu, bus, cycles) = step_bytes(&[opcode], |cpu| cpu.sp = 0x0300);
            assert_eq!(cycles, 11, "{opcode:#04x}");
            assert_eq!(cpu.pc, u16::from(opcode & 0x38), "{opcode:#04x}");
            assert_eq!(cpu.sp, 0x02FE, "{opcode:#04x}");
            assert_eq!(bus.borrow_mut().read(0x02FE), 0x01, "{opcode:#04x}");
            assert_eq!(bus.borrow_mut().read(0x02FF), 0x00, "{opcode:#04x}");
        }

        let pairs = [
            (0xC5u8, 0xC1u8, "BC"),
            (0xD5, 0xD1, "DE"),
            (0xE5, 0xE1, "HL"),
            (0xF5, 0xF1, "AF"),
        ];
        for (push, pop, name) in pairs {
            let (mut cpu, bus, cycles) = step_bytes(&[push, pop], |cpu| {
                match push {
                    0xC5 => cpu.bc = 0x12B5,
                    0xD5 => cpu.de = 0x12B5,
                    0xE5 => cpu.hl = 0x12B5,
                    _ => cpu.af = 0x12B5,
                }
                cpu.sp = 0x0300;
            });
            assert_eq!(cycles, 11, "{push:#04x}");
            assert_eq!(cpu.sp, 0x02FE, "{push:#04x}");
            assert_eq!(bus.borrow_mut().read(0x02FE), 0xB5, "{push:#04x}");
            assert_eq!(bus.borrow_mut().read(0x02FF), 0x12, "{push:#04x}");
            assert_eq!(value(&cpu, name), 0x12B5, "{push:#04x}");
            match pop {
                0xC1 => cpu.bc = 0,
                0xD1 => cpu.de = 0,
                0xE1 => cpu.hl = 0,
                _ => cpu.af = 0,
            }
            assert_eq!(cpu.step(), 10, "{pop:#04x}");
            assert_eq!(value(&cpu, name), 0x12B5, "{pop:#04x}");
            assert_eq!(cpu.sp, 0x0300, "{pop:#04x}");
        }
    }

    #[test]
    fn every_cb_opcode_reports_its_cycles_and_bumps_r_twice() {
        for opcode in 0u16..=255 {
            let opcode = opcode as u8;
            let (cpu, _, cycles) = step_bytes(&[0xCB, opcode], |cpu| cpu.hl = 0x0200);
            let expected = if opcode & 7 != 6 {
                8
            } else if opcode >> 6 == 1 {
                12
            } else {
                15
            };
            assert_eq!(cycles, expected, "{opcode:#04x}");
            assert_eq!(cpu.pc, 2, "{opcode:#04x}");
            assert_eq!(value(&cpu, "R"), 2, "{opcode:#04x}");
        }
    }

    fn run_cb(opcode: u8, prepare: impl FnOnce(&mut Z80)) -> (Z80, Rc<RefCell<Bus>>, u32) {
        step_bytes(&[0xCB, opcode], prepare)
    }

    #[test]
    fn cb_shifts_follow_the_result_and_sll_inserts_a_one() {
        let (cpu, _, cycles) = run_cb(0x07, |cpu| cpu.af = 0x8128);
        assert_eq!(cycles, 8);
        assert_eq!(value(&cpu, "A"), 0x03);
        assert_eq!(value(&cpu, "F"), 0x05);

        let (cpu, _, _) = run_cb(0x07, |cpu| cpu.af = 0x0012);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x44);

        let (cpu, _, _) = run_cb(0x0F, |cpu| cpu.af = 0x0128);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x81);

        let (cpu, _, _) = run_cb(0x17, |cpu| cpu.af = 0x7F28);
        assert_eq!(value(&cpu, "A"), 0xFE);
        assert_eq!(value(&cpu, "F"), 0xA8);

        let (cpu, _, _) = run_cb(0x1F, |cpu| cpu.af = 0x0129);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x81);

        let (cpu, _, _) = run_cb(0x27, |cpu| cpu.af = 0x8028);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x45);

        let (cpu, _, _) = run_cb(0x2F, |cpu| cpu.af = 0x8128);
        assert_eq!(value(&cpu, "A"), 0xC0);
        assert_eq!(value(&cpu, "F"), 0x85);

        let (cpu, _, _) = run_cb(0x37, |cpu| cpu.af = 0x803A);
        assert_eq!(value(&cpu, "A"), 0x01);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, _) = run_cb(0x37, |cpu| cpu.af = 0x7F00);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "F"), 0xAC);

        let (cpu, _, _) = run_cb(0x3F, |cpu| cpu.af = 0x8128);
        assert_eq!(value(&cpu, "A"), 0x40);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, _, cycles) = run_cb(0x00, |cpu| {
            cpu.bc = 0x8100;
            cpu.af = 0x0028;
            cpu.r = 0xFF;
        });
        assert_eq!(cycles, 8);
        assert_eq!(cpu.bc, 0x0300);
        assert_eq!(value(&cpu, "F"), 0x05);
        assert_eq!(value(&cpu, "R"), 0x81);

        for (opcode, plant) in [(0x01u8, 0u8), (0x02, 1), (0x03, 2), (0x04, 3), (0x05, 4)] {
            let (cpu, _, _) = run_cb(opcode, |cpu| {
                cpu.af = 0x0028;
                match plant {
                    0 => cpu.bc = 0x0081,
                    1 => cpu.de = 0x8100,
                    2 => cpu.de = 0x0081,
                    3 => cpu.hl = 0x8100,
                    _ => cpu.hl = 0x0081,
                }
            });
            let got = match plant {
                0 => cpu.bc,
                1 => cpu.de,
                2 => cpu.de,
                3 => cpu.hl,
                _ => cpu.hl,
            };
            let expected = match plant {
                0 | 2 | 4 => 0x0003,
                _ => 0x0300,
            };
            assert_eq!(got, expected, "{opcode:#04x}");
            assert_eq!(value(&cpu, "F"), 0x05, "{opcode:#04x}");
        }

        let (cpu, bus, cycles) = run_cb(0x06, |cpu| {
            cpu.hl = 0x0200;
            cpu.af = 0x0028;
            cpu.write_byte(0x0200, 0x81);
        });
        assert_eq!(cycles, 15);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x03);
        assert_eq!(value(&cpu, "F"), 0x05);

        let (_, bus, cycles) = run_cb(0x36, |cpu| {
            cpu.hl = 0x0200;
            cpu.write_byte(0x0200, 0x00);
        });
        assert_eq!(cycles, 15);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
    }

    #[test]
    fn bit_set_and_res_use_the_named_bit() {
        for n in 0u8..8 {
            let opcode = 0x40 + n * 8 + 7;
            let (cpu, _, cycles) = run_cb(opcode, |cpu| cpu.af = u16::from(1u8 << n) << 8);
            assert_eq!(cycles, 8, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), u16::from(1u8 << n), "{opcode:#04x}");
            let mut flags = 0x10u16;
            if n == 3 {
                flags |= 0x08;
            }
            if n == 5 {
                flags |= 0x20;
            }
            if n == 7 {
                flags |= 0x80;
            }
            assert_eq!(value(&cpu, "F"), flags, "{opcode:#04x}");
        }

        let (cpu, _, _) = run_cb(0x47, |cpu| cpu.af = 0x0001);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x55);

        let (cpu, _, _) = run_cb(0x47, |cpu| cpu.af = 0x0101);
        assert_eq!(value(&cpu, "A"), 0x01);
        assert_eq!(value(&cpu, "F"), 0x11);

        let (cpu, bus, cycles) = run_cb(0x46, |cpu| {
            cpu.hl = 0x0200;
            cpu.wz = 0x2800;
            cpu.af = 0x0001;
            cpu.write_byte(0x0200, 0x01);
        });
        assert_eq!(cycles, 12);
        assert_eq!(value(&cpu, "F"), 0x39);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x01);

        let (cpu, _, _) = run_cb(0x7E, |cpu| {
            cpu.hl = 0x0200;
            cpu.wz = 0x2800;
            cpu.write_byte(0x0200, 0x80);
        });
        assert_eq!(value(&cpu, "F"), 0xB8);

        let (cpu, _, cycles) = run_cb(0xC0, |cpu| {
            cpu.bc = 0x0000;
            cpu.af = 0x00FF;
        });
        assert_eq!(cycles, 8);
        assert_eq!(cpu.bc, 0x0100);
        assert_eq!(value(&cpu, "F"), 0xFF);

        let (cpu, _, _) = run_cb(0xB8, |cpu| {
            cpu.bc = 0x8000;
            cpu.af = 0x00FF;
        });
        assert_eq!(cpu.bc, 0x0000);
        assert_eq!(value(&cpu, "F"), 0xFF);

        let (cpu, bus, cycles) = run_cb(0xC6, |cpu| {
            cpu.hl = 0x0200;
            cpu.af = 0x00FF;
            cpu.write_byte(0x0200, 0x00);
        });
        assert_eq!(cycles, 15);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
        assert_eq!(value(&cpu, "F"), 0xFF);

        let (cpu, bus, _) = run_cb(0x86, |cpu| {
            cpu.hl = 0x0200;
            cpu.af = 0x00FF;
            cpu.write_byte(0x0200, 0x01);
        });
        assert_eq!(bus.borrow_mut().read(0x0200), 0x00);
        assert_eq!(value(&cpu, "F"), 0xFF);
    }

    type PortReads = Rc<RefCell<Vec<u16>>>;
    type PortWrites = Rc<RefCell<Vec<(u16, u8)>>>;

    struct LoggedPort {
        value: u8,
        reads: PortReads,
        writes: PortWrites,
    }

    impl PortDevice for LoggedPort {
        fn read_port(&mut self, address: u16) -> u8 {
            self.reads.borrow_mut().push(address);
            self.value
        }

        fn write_port(&mut self, address: u16, value: u8) {
            self.writes.borrow_mut().push((address, value));
        }
    }

    fn attach_logged_port(bus: &Rc<RefCell<Bus>>, value: u8) -> (PortReads, PortWrites) {
        let reads = Rc::new(RefCell::new(Vec::new()));
        let writes = Rc::new(RefCell::new(Vec::new()));
        bus.borrow_mut()
            .attach_port(
                0,
                0,
                false,
                LoggedPort {
                    value,
                    reads: Rc::clone(&reads),
                    writes: Rc::clone(&writes),
                },
            )
            .unwrap();
        (reads, writes)
    }

    fn run_ed(
        second: u8,
        tail: &[u8],
        prepare: impl FnOnce(&mut Z80),
    ) -> (Z80, Rc<RefCell<Bus>>, u32) {
        let mut bytes = vec![0xED, second];
        bytes.extend_from_slice(tail);
        step_bytes(&bytes, prepare)
    }

    fn plant_port(cpu: &mut Z80, value: u8, reads: PortReads, writes: PortWrites) {
        cpu.bus()
            .borrow_mut()
            .attach_port(
                0,
                0,
                false,
                LoggedPort {
                    value,
                    reads,
                    writes,
                },
            )
            .unwrap();
    }

    #[test]
    fn ed_in_and_out_use_bc() {
        let reads = Rc::new(RefCell::new(Vec::new()));
        let writes = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0x40, &[], {
            let reads = Rc::clone(&reads);
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x1234;
                cpu.af = 0x0029;
                plant_port(cpu, 0x80, reads, writes);
            }
        });
        assert_eq!(cycles, 12);
        assert_eq!(cpu.bc, 0x8034);
        assert_eq!(value(&cpu, "F"), 0x81);
        assert_eq!(cpu.pc, 2);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(reads.borrow().as_slice(), &[0x1234]);

        let reads = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0x48, &[], {
            let reads = Rc::clone(&reads);
            move |cpu| {
                cpu.bc = 0x0007;
                plant_port(cpu, 0x00, reads, Rc::new(RefCell::new(Vec::new())));
            }
        });
        assert_eq!(cycles, 12);
        assert_eq!(cpu.bc, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x44);
        assert_eq!(reads.borrow().as_slice(), &[0x0007]);

        for (opcode, plant) in [(0x50u8, 0u8), (0x58, 1), (0x60, 2), (0x68, 3), (0x78, 4)] {
            let (cpu, _, _) = run_ed(opcode, &[], |cpu| {
                cpu.bc = 0x0010;
                attach_logged_port(&cpu.bus(), 0x11);
            });
            let got = match plant {
                0 => cpu.de >> 8,
                1 => u16::from(cpu.de as u8),
                2 => cpu.hl >> 8,
                3 => u16::from(cpu.hl as u8),
                _ => value(&cpu, "A"),
            };
            assert_eq!(got, 0x11, "{opcode:#04x}");
            assert_eq!(cpu.bc, 0x0010, "{opcode:#04x}");
        }

        let writes = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0x41, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x1122;
                cpu.af = 0x00FF;
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(cycles, 12);
        assert_eq!(value(&cpu, "F"), 0xFF);
        assert_eq!(writes.borrow().as_slice(), &[(0x1122, 0x11)]);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let (_, _, _) = run_ed(0x49, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x1122;
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(writes.borrow().as_slice(), &[(0x1122, 0x22)]);

        for (opcode, plant, expected) in [
            (0x51u8, 0u8, 0x33u8),
            (0x59, 1, 0x44),
            (0x61, 2, 0x55),
            (0x69, 3, 0x66),
            (0x79, 4, 0x77),
        ] {
            let writes = Rc::new(RefCell::new(Vec::new()));
            let (_, _, _) = run_ed(opcode, &[], {
                let writes = Rc::clone(&writes);
                move |cpu| {
                    cpu.bc = 0x0008;
                    match plant {
                        0 => cpu.de = 0x3300,
                        1 => cpu.de = 0x0044,
                        2 => cpu.hl = 0x5500,
                        3 => cpu.hl = 0x0066,
                        _ => cpu.af = 0x7700,
                    }
                    plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
                }
            });
            assert_eq!(
                writes.borrow().as_slice(),
                &[(0x0008, expected)],
                "{opcode:#04x}"
            );
        }
    }

    #[test]
    fn ed_adc_and_sbc_hl_set_sixteen_bit_flags() {
        let (cpu, _, cycles) = run_ed(0x4A, &[], |cpu| {
            cpu.hl = 0x0FFF;
            cpu.bc = 0x0001;
            cpu.af = 0x0028;
        });
        assert_eq!(cycles, 15);
        assert_eq!(cpu.hl, 0x1000);
        assert_eq!(value(&cpu, "F"), 0x38);

        let (cpu, _, _) = run_ed(0x4A, &[], |cpu| {
            cpu.hl = 0xFFFF;
            cpu.bc = 0x0000;
            cpu.af = 0x0001;
        });
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x51);

        let (cpu, _, _) = run_ed(0x6A, &[], |cpu| {
            cpu.hl = 0x8000;
        });
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x45);

        let (cpu, _, _) = run_ed(0x42, &[], |cpu| {
            cpu.hl = 0x0000;
            cpu.bc = 0x0001;
        });
        assert_eq!(cpu.hl, 0xFFFF);
        assert_eq!(value(&cpu, "F"), 0x93);

        let (cpu, _, _) = run_ed(0x62, &[], |cpu| {
            cpu.hl = 0x1234;
        });
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x42);

        let (cpu, _, _) = run_ed(0x52, &[], |cpu| {
            cpu.hl = 0x1000;
            cpu.de = 0x0001;
            cpu.af = 0x0028;
        });
        assert_eq!(cpu.hl, 0x0FFF);
        assert_eq!(value(&cpu, "F"), 0x3A);

        let (cpu, _, _) = run_ed(0x7A, &[], |cpu| {
            cpu.hl = 0x0001;
            cpu.sp = 0x0001;
            cpu.af = 0x0001;
        });
        assert_eq!(cpu.hl, 0x0003);
        assert_eq!(value(&cpu, "F"), 0x00);

        let (cpu, _, _) = run_ed(0x72, &[], |cpu| {
            cpu.hl = 0x0001;
            cpu.sp = 0x0001;
        });
        assert_eq!(cpu.hl, 0x0000);
        assert_eq!(value(&cpu, "F"), 0x42);
    }

    #[test]
    fn ed_63_and_ed_6b_use_the_ed_timing() {
        let (cpu, bus, cycles) = run_ed(0x63, &[0x00, 0x01], |cpu| cpu.hl = 0xBEEF);
        assert_eq!(cycles, 20);
        assert_eq!(cpu.pc, 4);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(cpu.hl, 0xBEEF);
        assert_eq!(bus.borrow_mut().read(0x0100), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x0101), 0xBE);

        let (cpu, _, cycles) = run_ed(0x6B, &[0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0x34);
            cpu.write_byte(0x0101, 0x12);
        });
        assert_eq!(cycles, 20);
        assert_eq!(cpu.hl, 0x1234);

        let (cpu, bus, _) = run_ed(0x43, &[0x10, 0x01], |cpu| cpu.bc = 0x1122);
        assert_eq!(bus.borrow_mut().read(0x0110), 0x22);
        assert_eq!(bus.borrow_mut().read(0x0111), 0x11);
        assert_eq!(cpu.bc, 0x1122);

        let (cpu, bus, _) = run_ed(0x73, &[0x20, 0x01], |cpu| cpu.sp = 0x3344);
        assert_eq!(bus.borrow_mut().read(0x0120), 0x44);
        assert_eq!(bus.borrow_mut().read(0x0121), 0x33);
        assert_eq!(cpu.sp, 0x3344);

        let (cpu, _, _) = run_ed(0x4B, &[0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0x78);
            cpu.write_byte(0x0101, 0x56);
        });
        assert_eq!(cpu.bc, 0x5678);

        let (cpu, _, _) = run_ed(0x5B, &[0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0x02);
            cpu.write_byte(0x0101, 0x01);
        });
        assert_eq!(cpu.de, 0x0102);

        let (cpu, _, _) = run_ed(0x7B, &[0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0xFE);
            cpu.write_byte(0x0101, 0x02);
        });
        assert_eq!(cpu.sp, 0x02FE);
    }

    #[test]
    fn ed_neg_returns_im_and_interrupt_registers() {
        let (cpu, _, cycles) = run_ed(0x44, &[], |cpu| {
            cpu.af = 0x0128;
        });
        assert_eq!(cycles, 8);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "F"), 0xBB);

        let (cpu, _, _) = run_ed(0x44, &[], |cpu| cpu.af = 0x8000);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x87);

        let (cpu, _, cycles) = run_ed(0x45, &[], |cpu| {
            cpu.sp = 0x0100;
            cpu.iff1 = false;
            cpu.iff2 = true;
            cpu.write_byte(0x0100, 0x34);
            cpu.write_byte(0x0101, 0x12);
        });
        assert_eq!(cycles, 14);
        assert_eq!(cpu.pc, 0x1234);
        assert_eq!(cpu.sp, 0x0102);
        assert!(cpu.iff1);
        assert!(cpu.iff2);

        let (cpu, _, _) = run_ed(0x4D, &[], |cpu| {
            cpu.sp = 0x0100;
            cpu.iff1 = true;
            cpu.iff2 = false;
            cpu.write_byte(0x0100, 0x00);
            cpu.write_byte(0x0101, 0x02);
        });
        assert_eq!(cpu.pc, 0x0200);
        assert!(!cpu.iff1);

        for (opcode, im) in [(0x46u8, 0u8), (0x56, 1), (0x5E, 2)] {
            let (cpu, _, cycles) = run_ed(opcode, &[], |_| {});
            assert_eq!(cycles, 8, "{opcode:#04x}");
            assert_eq!(value(&cpu, "IM"), u16::from(im), "{opcode:#04x}");
        }

        let (cpu, _, cycles) = run_ed(0x47, &[], |cpu| {
            cpu.af = 0x3CFF;
        });
        assert_eq!(cycles, 9);
        assert_eq!(value(&cpu, "I"), 0x3C);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(value(&cpu, "F"), 0xFF);

        let (cpu, _, _) = run_ed(0x4F, &[], |cpu| cpu.af = 0x8000);
        assert_eq!(value(&cpu, "R"), 0x80);

        let (cpu, _, cycles) = run_ed(0x57, &[], |cpu| {
            cpu.i = 0x80;
            cpu.iff2 = true;
            cpu.af = 0x0029;
        });
        assert_eq!(cycles, 9);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "F"), 0x85);

        let (cpu, _, _) = run_ed(0x5F, &[], |cpu| {
            cpu.r = 0x7E;
            cpu.iff2 = true;
        });
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x44);
        assert_eq!(value(&cpu, "R"), 0x00);
    }

    #[test]
    fn rld_and_rrd_rotate_the_low_nibble() {
        let (cpu, bus, cycles) = run_ed(0x6F, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.af = 0x1201;
            cpu.write_byte(0x0200, 0x34);
        });
        assert_eq!(cycles, 18);
        assert_eq!(value(&cpu, "A"), 0x13);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x42);
        assert_eq!(value(&cpu, "F"), 0x01);

        let (cpu, bus, _) = run_ed(0x67, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.af = 0x1201;
            cpu.write_byte(0x0200, 0x34);
        });
        assert_eq!(value(&cpu, "A"), 0x14);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x23);
        assert_eq!(value(&cpu, "F"), 0x05);
    }

    #[test]
    fn block_transfer_and_compare_repeat_until_done() {
        let (cpu, bus, cycles) = run_ed(0xA0, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.de = 0x0210;
            cpu.bc = 0x0002;
            cpu.af = 0x00FF;
            cpu.write_byte(0x0200, 0x5A);
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.pc, 2);
        assert_eq!(bus.borrow_mut().read(0x0210), 0x5A);
        assert_eq!(cpu.hl, 0x0201);
        assert_eq!(cpu.de, 0x0211);
        assert_eq!(cpu.bc, 0x0001);
        assert_eq!(value(&cpu, "F"), 0xED);

        let (cpu, _, cycles) = run_ed(0xB0, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.de = 0x0210;
            cpu.bc = 0x0002;
            cpu.af = 0x00FF;
            cpu.write_byte(0x0200, 0x5A);
        });
        assert_eq!(cycles, 21);
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.bc, 0x0001);
        assert_eq!(value(&cpu, "F"), 0xED);

        let (cpu, _, cycles) = run_ed(0xB0, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.de = 0x0210;
            cpu.bc = 0x0001;
            cpu.af = 0x00FF;
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.pc, 2);
        assert_eq!(cpu.bc, 0x0000);
        assert_eq!(value(&cpu, "F"), 0xE9);

        let (cpu, bus, _) = run_ed(0xA8, &[], |cpu| {
            cpu.hl = 0x0201;
            cpu.de = 0x0211;
            cpu.bc = 0x0001;
            cpu.write_byte(0x0201, 0x5A);
        });
        assert_eq!(cpu.hl, 0x0200);
        assert_eq!(cpu.de, 0x0210);
        assert_eq!(bus.borrow_mut().read(0x0211), 0x5A);
        assert_eq!(value(&cpu, "F"), 0x00);

        let (cpu, _, cycles) = run_ed(0xA1, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.bc = 0x0002;
            cpu.af = 0x1029;
            cpu.write_byte(0x0200, 0x01);
        });
        assert_eq!(cycles, 16);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(cpu.hl, 0x0201);
        assert_eq!(cpu.bc, 0x0001);
        assert_eq!(value(&cpu, "F"), 0x3F);

        let (cpu, _, cycles) = run_ed(0xB1, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.bc = 0x0003;
            cpu.af = 0x2200;
            cpu.write_byte(0x0200, 0x22);
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.pc, 2);
        assert_eq!(cpu.bc, 0x0002);
        assert_eq!(value(&cpu, "F"), 0x46);

        let (cpu, _, cycles) = run_ed(0xB1, &[], |cpu| {
            cpu.hl = 0x0200;
            cpu.bc = 0x0002;
            cpu.af = 0x0100;
            cpu.write_byte(0x0200, 0x02);
        });
        assert_eq!(cycles, 21);
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.bc, 0x0001);
        assert_eq!(value(&cpu, "F"), 0x96);

        let (cpu, _, _) = run_ed(0xA9, &[], |cpu| {
            cpu.hl = 0x0201;
            cpu.bc = 0x0001;
            cpu.af = 0x2200;
            cpu.write_byte(0x0201, 0x22);
        });
        assert_eq!(cpu.hl, 0x0200);
        assert_eq!(value(&cpu, "F"), 0x42);
    }

    #[test]
    fn block_io_decrements_b_and_repeats_while_b_remains() {
        let reads = Rc::new(RefCell::new(Vec::new()));
        let (cpu, bus, cycles) = run_ed(0xA2, &[], {
            let reads = Rc::clone(&reads);
            move |cpu| {
                cpu.bc = 0x0230;
                cpu.hl = 0x0200;
                cpu.af = 0x00FF;
                plant_port(cpu, 0x77, reads, Rc::new(RefCell::new(Vec::new())));
            }
        });
        assert_eq!(cycles, 16);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x77);
        assert_eq!(cpu.bc, 0x0130);
        assert_eq!(cpu.hl, 0x0201);
        assert_eq!(value(&cpu, "F"), 0xBF);
        assert_eq!(reads.borrow().as_slice(), &[0x0230]);

        let (cpu, _, cycles) = run_ed(0xB2, &[], |cpu| {
            cpu.bc = 0x0130;
            cpu.hl = 0x0200;
            attach_logged_port(&cpu.bus(), 0x01);
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.pc, 2);
        assert_eq!(cpu.bc, 0x0030);
        assert_eq!(value(&cpu, "F"), 0x42);

        let (cpu, _, cycles) = run_ed(0xB2, &[], |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0200;
            attach_logged_port(&cpu.bus(), 0x01);
        });
        assert_eq!(cycles, 21);
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.bc, 0x0130);
        assert_eq!(value(&cpu, "F"), 0x02);

        let (cpu, bus, _) = run_ed(0xAA, &[], |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0201;
            attach_logged_port(&cpu.bus(), 0x77);
        });
        assert_eq!(cpu.hl, 0x0200);
        assert_eq!(cpu.bc, 0x0130);
        assert_eq!(bus.borrow_mut().read(0x0201), 0x77);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0xA3, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x0230;
                cpu.hl = 0x0200;
                cpu.af = 0x0000;
                cpu.write_byte(0x0200, 0x55);
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(cycles, 16);
        assert_eq!(cpu.bc, 0x0130);
        assert_eq!(cpu.hl, 0x0201);
        assert_eq!(value(&cpu, "F"), 0x02);
        assert_eq!(writes.borrow().as_slice(), &[(0x0130, 0x55)]);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let (_, _, _) = run_ed(0xA3, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x0130;
                cpu.hl = 0x0200;
                cpu.write_byte(0x0200, 0x55);
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(writes.borrow().as_slice(), &[(0x0030, 0x55)]);

        let (cpu, _, cycles) = run_ed(0xB3, &[], |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0200;
            cpu.write_byte(0x0200, 0x55);
            attach_logged_port(&cpu.bus(), 0);
        });
        assert_eq!(cycles, 21);
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.bc, 0x0130);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, _) = run_ed(0xAB, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x0230;
                cpu.hl = 0x0201;
                cpu.write_byte(0x0201, 0x55);
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(cpu.hl, 0x0200);
        assert_eq!(writes.borrow().as_slice(), &[(0x0130, 0x55)]);
    }

    #[test]
    fn ed_duplicates_repeat_neg_ret_and_im() {
        for opcode in [0x44u8, 0x4C, 0x54, 0x5C, 0x64, 0x6C, 0x74, 0x7C] {
            let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| cpu.af = 0x0128);
            assert_eq!(cycles, 8, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0xFF, "{opcode:#04x}");
            assert_eq!(value(&cpu, "F"), 0xBB, "{opcode:#04x}");
        }

        for opcode in [0x45u8, 0x55, 0x65, 0x75, 0x4D, 0x5D, 0x6D, 0x7D] {
            let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| {
                cpu.sp = 0x0100;
                cpu.iff1 = false;
                cpu.iff2 = true;
                cpu.write_byte(0x0100, 0x34);
                cpu.write_byte(0x0101, 0x12);
            });
            assert_eq!(cycles, 14, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1234, "{opcode:#04x}");
            assert!(cpu.iff1, "{opcode:#04x}");
        }

        for (opcode, im) in [
            (0x46u8, 0u8),
            (0x4E, 0),
            (0x66, 0),
            (0x6E, 0),
            (0x56, 1),
            (0x76, 1),
            (0x5E, 2),
            (0x7E, 2),
        ] {
            let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| cpu.im = if im == 2 { 0 } else { 2 });
            assert_eq!(cycles, 8, "{opcode:#04x}");
            assert_eq!(cpu.im, im, "{opcode:#04x}");
        }
    }

    #[test]
    fn ed_70_reads_the_port_and_ed_71_writes_zero() {
        let reads = Rc::new(RefCell::new(Vec::new()));
        let writes = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0x70, &[], {
            let reads = Rc::clone(&reads);
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x1234;
                cpu.af = 0x1129;
                plant_port(cpu, 0x80, reads, writes);
            }
        });
        assert_eq!(cycles, 12);
        assert_eq!(value(&cpu, "A"), 0x11);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(value(&cpu, "F"), 0x81);
        assert_eq!(reads.borrow().as_slice(), &[0x1234]);
        assert!(writes.borrow().is_empty());

        let (cpu, _, _) = run_ed(0x70, &[], |cpu| {
            cpu.bc = 0x0007;
            cpu.af = 0x5500;
            attach_logged_port(&cpu.bus(), 0x00);
        });
        assert_eq!(value(&cpu, "A"), 0x55);
        assert_eq!(cpu.bc, 0x0007);
        assert_eq!(value(&cpu, "F"), 0x44);

        let writes = Rc::new(RefCell::new(Vec::new()));
        let reads = Rc::new(RefCell::new(Vec::new()));
        let (cpu, _, cycles) = run_ed(0x71, &[], {
            let writes = Rc::clone(&writes);
            let reads = Rc::clone(&reads);
            move |cpu| {
                cpu.bc = 0x1234;
                cpu.af = 0xFFFF;
                plant_port(cpu, 0xFF, reads, writes);
            }
        });
        assert_eq!(cycles, 12);
        assert_eq!(cpu.af, 0xFFFF);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(writes.borrow().as_slice(), &[(0x1234, 0x00)]);
        assert!(reads.borrow().is_empty());
    }

    #[test]
    fn an_ed_byte_outside_the_table_is_an_eight_cycle_nop() {
        for opcode in [0x00u8, 0x3F, 0x77, 0x7F, 0x80, 0x9F, 0xC0, 0xFF] {
            let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| {
                cpu.af = 0x1234;
                cpu.bc = 0x5678;
                cpu.hl = 0x9ABC;
                cpu.im = 2;
            });
            assert_eq!(cycles, 8, "{opcode:#04x}");
            assert_eq!(cpu.pc, 2, "{opcode:#04x}");
            assert_eq!(value(&cpu, "R"), 2, "{opcode:#04x}");
            assert_eq!(cpu.af, 0x1234, "{opcode:#04x}");
            assert_eq!(cpu.bc, 0x5678, "{opcode:#04x}");
            assert_eq!(cpu.hl, 0x9ABC, "{opcode:#04x}");
            assert_eq!(cpu.im, 2, "{opcode:#04x}");
        }
    }

    #[test]
    fn index_prefixes_replace_hl_and_keep_iy_apart_from_ix() {
        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x21, 0x34, 0x12], |_| {});
        assert_eq!(cycles, 14);
        assert_eq!(cpu.ix, 0x1234);
        assert_eq!(cpu.hl, 0);
        assert_eq!(cpu.pc, 4);
        assert_eq!(value(&cpu, "R"), 2);

        let (cpu, _, cycles) = step_bytes(&[0xFD, 0x21, 0x78, 0x56], |cpu| cpu.ix = 0x1111);
        assert_eq!(cycles, 14);
        assert_eq!(cpu.iy, 0x5678);
        assert_eq!(cpu.ix, 0x1111);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x22, 0x00, 0x01], |cpu| cpu.ix = 0xBEEF);
        assert_eq!(cycles, 20);
        assert_eq!(bus.borrow_mut().read(0x0100), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x0101), 0xBE);
        assert_eq!(cpu.ix, 0xBEEF);

        let (cpu, _, cycles) = step_bytes(&[0xFD, 0x2A, 0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0x34);
            cpu.write_byte(0x0101, 0x12);
        });
        assert_eq!(cycles, 20);
        assert_eq!(cpu.iy, 0x1234);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x23], |cpu| {
            cpu.ix = 0x00FF;
            cpu.af = 0x00FF;
        });
        assert_eq!(cycles, 10);
        assert_eq!(cpu.ix, 0x0100);
        assert_eq!(value(&cpu, "F"), 0xFF);

        let (cpu, _, _) = step_bytes(&[0xDD, 0x2B], |cpu| cpu.ix = 0x0100);
        assert_eq!(cpu.ix, 0x00FF);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x09], |cpu| {
            cpu.ix = 0x0FFF;
            cpu.bc = 0x0001;
            cpu.af = 0x00EC;
        });
        assert_eq!(cycles, 15);
        assert_eq!(cpu.ix, 0x1000);
        assert_eq!(value(&cpu, "F"), 0xFC);
        assert_eq!(cpu.hl, 0);

        let (cpu, _, _) = step_bytes(&[0xFD, 0x29], |cpu| {
            cpu.iy = 0x8000;
            cpu.af = 0x0028;
        });
        assert_eq!(cpu.iy, 0);
        assert_eq!(value(&cpu, "F"), 0x29);

        let (cpu, _, _) = step_bytes(&[0xDD, 0x39], |cpu| {
            cpu.ix = 0x0010;
            cpu.sp = 0x0020;
            cpu.af = 0x00FF;
        });
        assert_eq!(cpu.ix, 0x0030);
        assert_eq!(value(&cpu, "F"), 0xEC);
    }

    #[test]
    fn index_halves_and_displacements_use_the_named_register() {
        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x24], |cpu| {
            cpu.ix = 0x7F00;
            cpu.hl = 0x1111;
            cpu.af = 0x0029;
        });
        assert_eq!(cycles, 8);
        assert_eq!(cpu.ix, 0x8000);
        assert_eq!(cpu.hl, 0x1111);
        assert_eq!(value(&cpu, "F"), 0x95);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x2E, 0x5A], |cpu| cpu.ix = 0x1200);
        assert_eq!(cycles, 11);
        assert_eq!(cpu.ix, 0x125A);
        assert_eq!(value(&cpu, "R"), 2);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x44], |cpu| {
            cpu.ix = 0xAB00;
            cpu.bc = 0x0000;
        });
        assert_eq!(cycles, 8);
        assert_eq!(cpu.bc, 0xAB00);
        assert_eq!(cpu.ix, 0xAB00);

        let (cpu, _, cycles) = step_bytes(&[0xFD, 0x6E, 0x00], |cpu| {
            cpu.iy = 0x0200;
            cpu.hl = 0x2200;
            cpu.write_byte(0x0200, 0x11);
        });
        assert_eq!(cycles, 19);
        assert_eq!(cpu.hl, 0x2211);
        assert_eq!(cpu.iy, 0x0200);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x77, 0x05], |cpu| {
            cpu.ix = 0x0200;
            cpu.hl = 0x00AA;
            cpu.af = 0x5A00;
        });
        assert_eq!(cycles, 19);
        assert_eq!(bus.borrow_mut().read(0x0205), 0x5A);
        assert_eq!(cpu.hl, 0x00AA);
        assert_eq!(cpu.ix, 0x0200);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x7E, 0xFE], |cpu| {
            cpu.ix = 0x0210;
            cpu.write_byte(0x020E, 0x42);
        });
        assert_eq!(cycles, 19);
        assert_eq!(value(&cpu, "A"), 0x42);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x86, 0x01], |cpu| {
            cpu.ix = 0x0200;
            cpu.af = 0x1000;
            cpu.write_byte(0x0201, 0x01);
        });
        assert_eq!(cycles, 19);
        assert_eq!(value(&cpu, "A"), 0x11);
        assert_eq!(value(&cpu, "F"), 0x00);

        let (cpu, _, _) = step_bytes(&[0xFD, 0x84], |cpu| {
            cpu.iy = 0x0300;
            cpu.af = 0x1000;
        });
        assert_eq!(value(&cpu, "A"), 0x13);
        assert_eq!(cpu.hl, 0);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x34, 0x02], |cpu| {
            cpu.ix = 0x0200;
            cpu.af = 0x0029;
            cpu.write_byte(0x0202, 0x7F);
        });
        assert_eq!(cycles, 23);
        assert_eq!(bus.borrow_mut().read(0x0202), 0x80);
        assert_eq!(value(&cpu, "F"), 0x95);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x36, 0x03, 0x99], |cpu| cpu.ix = 0x0200);
        assert_eq!(cycles, 19);
        assert_eq!(bus.borrow_mut().read(0x0203), 0x99);
        assert_eq!(cpu.pc, 4);
    }

    #[test]
    fn index_stack_jumps_and_prefix_fallthrough() {
        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xE5], |cpu| {
            cpu.ix = 0xBEEF;
            cpu.sp = 0x0300;
        });
        assert_eq!(cycles, 15);
        assert_eq!(cpu.sp, 0x02FE);
        assert_eq!(bus.borrow_mut().read(0x02FE), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x02FF), 0xBE);

        let (cpu, _, cycles) = step_bytes(&[0xFD, 0xE1], |cpu| {
            cpu.sp = 0x0300;
            cpu.write_byte(0x0300, 0x34);
            cpu.write_byte(0x0301, 0x12);
        });
        assert_eq!(cycles, 14);
        assert_eq!(cpu.iy, 0x1234);
        assert_eq!(cpu.hl, 0);
        assert_eq!(cpu.sp, 0x0302);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0xE9], |cpu| cpu.ix = 0x0200);
        assert_eq!(cycles, 8);
        assert_eq!(cpu.pc, 0x0200);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0xF9], |cpu| cpu.ix = 0x1234);
        assert_eq!(cycles, 10);
        assert_eq!(cpu.sp, 0x1234);
        assert_eq!(cpu.hl, 0);

        let (cpu, _, _) = step_bytes(&[0xDD, 0xEB], |cpu| {
            cpu.ix = 0x1111;
            cpu.de = 0x2222;
        });
        assert_eq!(cpu.ix, 0x2222);
        assert_eq!(cpu.de, 0x1111);
        assert_eq!(cpu.hl, 0);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xE3], |cpu| {
            cpu.ix = 0x1111;
            cpu.sp = 0x0300;
            cpu.write_byte(0x0300, 0x22);
            cpu.write_byte(0x0301, 0x33);
        });
        assert_eq!(cycles, 23);
        assert_eq!(cpu.ix, 0x3322);
        assert_eq!(cpu.sp, 0x0300);
        assert_eq!(bus.borrow_mut().read(0x0300), 0x11);
        assert_eq!(bus.borrow_mut().read(0x0301), 0x11);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x00], |cpu| {
            cpu.ix = 0x1234;
            cpu.hl = 0x5678;
        });
        assert_eq!(cycles, 8);
        assert_eq!(cpu.pc, 2);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(cpu.ix, 0x1234);
        assert_eq!(cpu.hl, 0x5678);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x01, 0x34, 0x12], |_| {});
        assert_eq!(cycles, 14);
        assert_eq!(cpu.bc, 0x1234);
        assert_eq!(cpu.ix, 0);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0xED, 0x44], |cpu| {
            cpu.af = 0x0100;
            cpu.ix = 0x2222;
        });
        assert_eq!(cycles, 12);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(cpu.ix, 0x2222);
        assert_eq!(value(&cpu, "R"), 3);

        let (cpu, _, cycles) = step_bytes(&[0xDD, 0x76], |_| {});
        assert_eq!(cycles, 8);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 2);

        let (mut cpu, _, cycles) = step_bytes(&[0xDD, 0xFD, 0x23], |cpu| {
            cpu.ix = 0x1000;
            cpu.iy = 0x0010;
        });
        assert_eq!(cycles, 4);
        assert_eq!(cpu.pc, 1);
        assert_eq!(value(&cpu, "R"), 1);
        assert_eq!(cpu.ix, 0x1000);
        assert_eq!(cpu.iy, 0x0010);
        let cycles = cpu.step();
        assert_eq!(cycles, 10);
        assert_eq!(cpu.pc, 3);
        assert_eq!(value(&cpu, "R"), 3);
        assert_eq!(cpu.ix, 0x1000);
        assert_eq!(cpu.iy, 0x0011);
    }

    #[test]
    fn indexed_cb_writes_memory_and_the_named_register() {
        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xCB, 0x01, 0x06], |cpu| {
            cpu.ix = 0x0200;
            cpu.af = 0x0028;
            cpu.write_byte(0x0201, 0x81);
        });
        assert_eq!(cycles, 23);
        assert_eq!(bus.borrow_mut().read(0x0201), 0x03);
        assert_eq!(value(&cpu, "F"), 0x05);
        assert_eq!(value(&cpu, "R"), 3);
        assert_eq!(cpu.bc, 0);

        let (cpu, bus, cycles) = step_bytes(&[0xFD, 0xCB, 0x00, 0x00], |cpu| {
            cpu.iy = 0x0200;
            cpu.af = 0x0028;
            cpu.write_byte(0x0200, 0x81);
        });
        assert_eq!(cycles, 23);
        assert_eq!(bus.borrow_mut().read(0x0200), 0x03);
        assert_eq!(cpu.bc, 0x0300);
        assert_eq!(cpu.hl, 0);

        let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xCB, 0x02, 0x46], |cpu| {
            cpu.ix = 0x0200;
            cpu.af = 0x0001;
            cpu.wz = 0x2800;
            cpu.write_byte(0x0202, 0x01);
        });
        assert_eq!(cycles, 20);
        assert_eq!(value(&cpu, "F"), 0x11);
        assert_eq!(bus.borrow_mut().read(0x0202), 0x01);
        assert_eq!(cpu.bc, 0);
        assert_eq!(cpu.wz, 0x0202);

        let (cpu, bus, _) = step_bytes(&[0xDD, 0xCB, 0x00, 0xC5], |cpu| {
            cpu.ix = 0x0200;
            cpu.af = 0x00FF;
            cpu.write_byte(0x0200, 0x00);
        });
        assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
        assert_eq!(cpu.hl, 0x0001);
        assert_eq!(value(&cpu, "F"), 0xFF);
    }

    #[test]
    fn ei_enables_interrupts_after_the_following_instruction() {
        let (mut cpu, bus, cycles) = step_bytes(&[0xFB, 0x3C, 0x00], |cpu| {
            cpu.af = 0x1000;
            cpu.im = 1;
            cpu.sp = 0x0300;
            cpu.set_int(true);
        });
        assert_eq!(cycles, 4);
        assert!(!cpu.iff1);
        assert!(!cpu.iff2);

        let cycles = cpu.step();
        assert_eq!(cycles, 4);
        assert_eq!(value(&cpu, "A"), 0x11);
        assert!(cpu.iff1);
        assert!(cpu.iff2);
        assert_eq!(cpu.pc, 2);

        let cycles = cpu.step();
        assert_eq!(cycles, 13);
        assert_eq!(cpu.pc, 0x0038);
        assert!(!cpu.iff1);
        assert!(!cpu.iff2);
        assert_eq!(cpu.sp, 0x02FE);
        assert_eq!(bus.borrow_mut().read(0x02FE), 0x02);
        assert_eq!(bus.borrow_mut().read(0x02FF), 0x00);

        let (mut cpu, _, cycles) = step_bytes(&[0xFB, 0xF3, 0x00], |cpu| {
            cpu.set_int(true);
            cpu.im = 1;
        });
        assert_eq!(cycles, 4);
        let cycles = cpu.step();
        assert_eq!(cycles, 4);
        assert!(!cpu.iff1);
        let cycles = cpu.step();
        assert_eq!(cycles, 4);
        assert_eq!(cpu.pc, 3);
    }

    #[test]
    fn nmi_during_halt_pushes_the_instruction_after_halt() {
        let (mut cpu, bus, cycles) = step_bytes(&[0x76, 0x3C], |cpu| {
            cpu.iff1 = true;
            cpu.iff2 = true;
            cpu.sp = 0x0300;
            cpu.write_byte(0x0066, 0x00);
        });
        assert_eq!(cycles, 4);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 1);

        cpu.set_nmi(true);
        let cycles = cpu.step();
        assert_eq!(cycles, 11);
        assert!(!cpu.halted());
        assert_eq!(cpu.pc, 0x0066);
        assert!(!cpu.iff1);
        assert!(cpu.iff2);
        assert_eq!(value(&cpu, "R"), 2);
        assert_eq!(bus.borrow_mut().read(0x02FE), 0x01);
        assert_eq!(bus.borrow_mut().read(0x02FF), 0x00);

        let cycles = cpu.step();
        assert_eq!(cycles, 4);
        assert_eq!(cpu.pc, 0x0067);

        cpu.set_nmi(false);
        cpu.set_nmi(true);
        let cycles = cpu.step();
        assert_eq!(cycles, 11);
        assert_eq!(cpu.pc, 0x0066);
        assert_eq!(cpu.sp, 0x02FC);
        assert_eq!(bus.borrow_mut().read(0x02FC), 0x67);
    }

    #[test]
    fn maskable_interrupts_follow_the_mode_and_yield_to_nmi() {
        let (cpu, bus, cycles) = step_bytes(&[0x3C], |cpu| {
            cpu.af = 0x1000;
            cpu.iff1 = true;
            cpu.iff2 = true;
            cpu.im = 1;
            cpu.sp = 0x0300;
            cpu.set_int(true);
        });
        assert_eq!(cycles, 13);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(cpu.pc, 0x0038);
        assert_eq!(bus.borrow_mut().read(0x02FE), 0x00);
        assert!(!cpu.iff1);

        let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
            cpu.iff1 = true;
            cpu.im = 0;
            cpu.sp = 0x0300;
            cpu.set_data_bus(0xFF);
            cpu.set_int(true);
        });
        assert_eq!(cycles, 11);
        assert_eq!(cpu.pc, 0x0038);

        let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
            cpu.af = 0x1000;
            cpu.iff1 = true;
            cpu.im = 0;
            cpu.set_data_bus(0x3C);
            cpu.set_int(true);
        });
        assert_eq!(cycles, 4);
        assert_eq!(value(&cpu, "A"), 0x11);
        assert_eq!(cpu.pc, 0);

        let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
            cpu.iff1 = true;
            cpu.im = 2;
            cpu.i = 0x01;
            cpu.sp = 0x0300;
            cpu.set_data_bus(0x80);
            cpu.write_byte(0x0180, 0x34);
            cpu.write_byte(0x0181, 0x12);
            cpu.set_int(true);
        });
        assert_eq!(cycles, 19);
        assert_eq!(cpu.pc, 0x1234);
        assert!(!cpu.iff2);

        let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
            cpu.iff1 = true;
            cpu.im = 1;
            cpu.set_int(true);
            cpu.set_nmi(true);
        });
        assert_eq!(cycles, 11);
        assert_eq!(cpu.pc, 0x0066);

        let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
            cpu.im = 1;
            cpu.set_int(true);
        });
        assert_eq!(cycles, 4);
        assert_eq!(cpu.pc, 1);
    }

    #[test]
    fn undocumented_flag_bits_follow_the_result_and_wz_follows_the_address() {
        let (cpu, _, _) = step_bytes(&[0xB8], |cpu| {
            cpu.af = 0x2800;
            cpu.bc = 0x2800;
        });
        assert_eq!(value(&cpu, "A"), 0x28);
        assert_eq!(value(&cpu, "F"), 0x6A);

        let (cpu, _, _) = step_bytes(&[0xB8], |cpu| cpu.bc = 0x0100);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "F"), 0x93);

        let (cpu, _, _) = step_bytes(&[0x2A, 0x00, 0x01], |cpu| {
            cpu.write_byte(0x0100, 0x34);
            cpu.write_byte(0x0101, 0x12);
        });
        assert_eq!(cpu.hl, 0x1234);
        assert_eq!(cpu.wz, 0x0101);

        let (cpu, _, _) = step_bytes(&[0x0A], |cpu| {
            cpu.bc = 0x0200;
            cpu.write_byte(0x0200, 0x5A);
        });
        assert_eq!(value(&cpu, "A"), 0x5A);
        assert_eq!(cpu.wz, 0x0201);

        let (cpu, _, _) = step_bytes(&[0x18, 0x05], |cpu| cpu.wz = 0x1111);
        assert_eq!(cpu.pc, 7);
        assert_eq!(cpu.wz, 7);

        let (cpu, _, _) = step_bytes(&[0x20, 0x05], |cpu| {
            cpu.af = 0x0040;
            cpu.wz = 0x1111;
        });
        assert_eq!(cpu.pc, 2);
        assert_eq!(cpu.wz, 0x1111);

        let (cpu, _, _) = step_bytes(&[0xC3, 0x40, 0x01], |_| {});
        assert_eq!(cpu.pc, 0x0140);
        assert_eq!(cpu.wz, 0x0140);

        let (cpu, _, _) = step_bytes(&[0xC2, 0x40, 0x01], |cpu| {
            cpu.af = 0x0040;
            cpu.wz = 0x2222;
        });
        assert_eq!(cpu.pc, 3);
        assert_eq!(cpu.wz, 0x2222);

        let (cpu, _, _) = step_bytes(&[0xDD, 0x7E, 0x05], |cpu| {
            cpu.ix = 0x0200;
            cpu.write_byte(0x0205, 0x42);
        });
        assert_eq!(value(&cpu, "A"), 0x42);
        assert_eq!(cpu.wz, 0x0205);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct CpuImage {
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

    fn fresh_image() -> CpuImage {
        CpuImage {
            af: 0x0000,
            bc: 0x0102,
            de: 0x0304,
            hl: 0x0110,
            af_alt: 0x55AA,
            bc_alt: 0x1111,
            de_alt: 0x2222,
            hl_alt: 0x3333,
            ix: 0x0040,
            iy: 0x0050,
            sp: 0x0200,
            pc: 0,
            wz: 0x7777,
            i: 0x10,
            r: 0,
            iff1: false,
            iff2: true,
            im: 2,
            halted: false,
        }
    }

    fn plant_coverage(cpu: &mut Z80) {
        let image = fresh_image();
        cpu.af = image.af;
        cpu.bc = image.bc;
        cpu.de = image.de;
        cpu.hl = image.hl;
        cpu.af_alt = image.af_alt;
        cpu.bc_alt = image.bc_alt;
        cpu.de_alt = image.de_alt;
        cpu.hl_alt = image.hl_alt;
        cpu.ix = image.ix;
        cpu.iy = image.iy;
        cpu.sp = image.sp;
        cpu.wz = image.wz;
        cpu.i = image.i;
        cpu.r = image.r;
        cpu.iff1 = image.iff1;
        cpu.iff2 = image.iff2;
        cpu.im = image.im;
    }

    fn image_of(cpu: &Z80) -> CpuImage {
        CpuImage {
            af: cpu.af,
            bc: cpu.bc,
            de: cpu.de,
            hl: cpu.hl,
            af_alt: cpu.af_alt,
            bc_alt: cpu.bc_alt,
            de_alt: cpu.de_alt,
            hl_alt: cpu.hl_alt,
            ix: cpu.ix,
            iy: cpu.iy,
            sp: cpu.sp,
            pc: cpu.pc,
            wz: cpu.wz,
            i: cpu.i,
            r: cpu.r,
            iff1: cpu.iff1,
            iff2: cpu.iff2,
            im: cpu.im,
            halted: cpu.halted,
        }
    }

    fn read_mem(mem: &[u8; 0x400], address: u16) -> u8 {
        mem.get(usize::from(address)).copied().unwrap_or(0xFF)
    }

    fn write_mem(mem: &mut [u8; 0x400], address: u16, value: u8) {
        if let Some(slot) = mem.get_mut(usize::from(address)) {
            *slot = value;
        }
    }

    impl CpuImage {
        fn a(self) -> u8 {
            (self.af >> 8) as u8
        }

        fn f(self) -> u8 {
            self.af as u8
        }

        fn set_a(&mut self, value: u8) {
            self.af = (u16::from(value) << 8) | u16::from(self.f());
        }

        fn set_f(&mut self, value: u8) {
            self.af = (u16::from(self.a()) << 8) | u16::from(value);
        }

        fn bump(&mut self) {
            self.r = (self.r & 0x80) | self.r.wrapping_add(1) & 0x7F;
        }

        fn reg(self, index: u8) -> u8 {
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
            let wide = u16::from(value);
            match index {
                0 => self.bc = (self.bc & 0x00FF) | (wide << 8),
                1 => self.bc = (self.bc & 0xFF00) | wide,
                2 => self.de = (self.de & 0x00FF) | (wide << 8),
                3 => self.de = (self.de & 0xFF00) | wide,
                4 => self.hl = (self.hl & 0x00FF) | (wide << 8),
                5 => self.hl = (self.hl & 0xFF00) | wide,
                _ => self.set_a(value),
            }
        }

        fn pair(self, index: u8) -> u16 {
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

        fn stack_pair(self, index: u8) -> u16 {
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
    }

    fn fetch(cpu: &mut CpuImage, mem: &[u8; 0x400]) -> u8 {
        let byte = read_mem(mem, cpu.pc);
        cpu.pc = cpu.pc.wrapping_add(1);
        byte
    }

    fn fetch_word(cpu: &mut CpuImage, mem: &[u8; 0x400]) -> u16 {
        let low = fetch(cpu, mem);
        let high = fetch(cpu, mem);
        u16::from(low) | (u16::from(high) << 8)
    }

    fn push_word(cpu: &mut CpuImage, mem: &mut [u8; 0x400], value: u16) {
        cpu.sp = cpu.sp.wrapping_sub(1);
        write_mem(mem, cpu.sp, (value >> 8) as u8);
        cpu.sp = cpu.sp.wrapping_sub(1);
        write_mem(mem, cpu.sp, value as u8);
    }

    fn pop_word(cpu: &mut CpuImage, mem: &[u8; 0x400]) -> u16 {
        let address = cpu.sp;
        let low = read_mem(mem, address);
        cpu.sp = address.wrapping_add(1);
        let high = read_mem(mem, cpu.sp);
        cpu.sp = cpu.sp.wrapping_add(1);
        cpu.wz = address.wrapping_add(1);
        u16::from(low) | (u16::from(high) << 8)
    }

    fn read_reg(cpu: &CpuImage, mem: &[u8; 0x400], index: u8) -> u8 {
        if index == 6 {
            read_mem(mem, cpu.hl)
        } else {
            cpu.reg(index)
        }
    }

    fn write_reg(cpu: &mut CpuImage, mem: &mut [u8; 0x400], index: u8, value: u8) {
        if index == 6 {
            write_mem(mem, cpu.hl, value);
        } else {
            cpu.set_reg(index, value);
        }
    }

    fn flag_pack(result: u8, half: bool, pv: bool, subtract: bool, carry: bool) -> u8 {
        let mut out = result & 0x28;
        if result & 0x80 != 0 {
            out |= 0x80;
        }
        if result == 0 {
            out |= 0x40;
        }
        if half {
            out |= 0x10;
        }
        if pv {
            out |= 0x04;
        }
        if subtract {
            out |= 0x02;
        }
        if carry {
            out |= 0x01;
        }
        out
    }

    fn add_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
        let sum = u16::from(a) + u16::from(value) + u16::from(carry);
        let result = sum as u8;
        let half = (a & 0x0F) + (value & 0x0F) + carry > 0x0F;
        let overflow = ((a ^ result) & (value ^ result) & 0x80) != 0;
        (result, flag_pack(result, half, overflow, false, sum > 0xFF))
    }

    fn sub_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
        let diff = i16::from(a) - i16::from(value) - i16::from(carry);
        let result = diff as u8;
        let half = (a & 0x0F) < (value & 0x0F) + carry;
        let overflow = ((a ^ value) & (a ^ result) & 0x80) != 0;
        (result, flag_pack(result, half, overflow, true, diff < 0))
    }

    fn apply_alu(cpu: &mut CpuImage, y: u8, value: u8) {
        let a = cpu.a();
        let carry_in = cpu.f() & 0x01;
        let (result, mut flags) = match y {
            0 => add_flags(a, value, 0),
            1 => add_flags(a, value, carry_in),
            2 | 7 => sub_flags(a, value, 0),
            3 => sub_flags(a, value, carry_in),
            4 => {
                let result = a & value;
                let parity = result.count_ones().is_multiple_of(2);
                (result, flag_pack(result, true, parity, false, false))
            }
            5 => {
                let result = a ^ value;
                let parity = result.count_ones().is_multiple_of(2);
                (result, flag_pack(result, false, parity, false, false))
            }
            _ => {
                let result = a | value;
                let parity = result.count_ones().is_multiple_of(2);
                (result, flag_pack(result, false, parity, false, false))
            }
        };
        if y == 7 {
            flags = (flags & !0x28) | (a & 0x28);
        } else {
            cpu.set_a(result);
        }
        cpu.set_f(flags);
    }

    fn cond_met(flags: u8, cond: u8) -> bool {
        let mask = match cond {
            0 | 1 => 0x40,
            2 | 3 => 0x01,
            4 | 5 => 0x04,
            _ => 0x80,
        };
        let set = flags & mask != 0;
        set == (cond & 1 == 1)
    }

    fn model_primary(opcode: u8) -> (CpuImage, [u8; 0x400], u32) {
        let mut cpu = fresh_image();
        let mut mem = [0u8; 0x400];
        mem[0] = opcode;
        mem[1] = 0x00;
        mem[2] = 0x01;
        cpu.bump();
        cpu.pc = 1;
        let cycles = dispatch_primary(&mut cpu, &mut mem, opcode);
        (cpu, mem, cycles)
    }

    fn model_cb(opcode: u8) -> (CpuImage, [u8; 0x400], u32) {
        let mut cpu = fresh_image();
        let mut mem = [0u8; 0x400];
        mem[0] = 0xCB;
        mem[1] = opcode;
        cpu.bump();
        cpu.pc = 1;
        let cycles = dispatch_primary(&mut cpu, &mut mem, 0xCB);
        (cpu, mem, cycles)
    }

    fn model_ed(opcode: u8) -> (CpuImage, [u8; 0x400], u32) {
        let mut cpu = fresh_image();
        let mut mem = [0u8; 0x400];
        mem[0] = 0xED;
        mem[1] = opcode;
        mem[2] = 0x00;
        mem[3] = 0x01;
        cpu.bump();
        cpu.pc = 1;
        let cycles = dispatch_primary(&mut cpu, &mut mem, 0xED);
        (cpu, mem, cycles)
    }

    fn dispatch_primary(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        match opcode {
            0x00 => 4,
            0x76 => {
                cpu.halted = true;
                4
            }
            0xCB => {
                let second = fetch(cpu, mem);
                cpu.bump();
                apply_cb(cpu, mem, second)
            }
            0xED => {
                let second = fetch(cpu, mem);
                cpu.bump();
                apply_ed(cpu, mem, second)
            }
            0xDD | 0xFD => {
                let _second = fetch(cpu, mem);
                cpu.bump();
                8
            }
            0x10 => {
                let b = cpu.reg(0).wrapping_sub(1);
                cpu.set_reg(0, b);
                if b == 0 {
                    let _disp = fetch(cpu, mem);
                    8
                } else {
                    relative(cpu, mem);
                    13
                }
            }
            0x18 => {
                relative(cpu, mem);
                12
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let cond = (opcode >> 3) & 3;
                if cond_met(cpu.f(), cond) {
                    relative(cpu, mem);
                    12
                } else {
                    let _disp = fetch(cpu, mem);
                    7
                }
            }
            0x01..=0x3F => apply_loads(cpu, mem, opcode),
            0x40..=0x7F => {
                let y = (opcode >> 3) & 7;
                let z = opcode & 7;
                let value = read_reg(cpu, mem, z);
                write_reg(cpu, mem, y, value);
                if y == 6 || z == 6 { 7 } else { 4 }
            }
            0x80..=0xBF => {
                let y = (opcode >> 3) & 7;
                let z = opcode & 7;
                let value = read_reg(cpu, mem, z);
                apply_alu(cpu, y, value);
                if z == 6 { 7 } else { 4 }
            }
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE => {
                let y = (opcode >> 3) & 7;
                let value = fetch(cpu, mem);
                apply_alu(cpu, y, value);
                7
            }
            0xD3 => {
                let n = fetch(cpu, mem);
                let address = (u16::from(cpu.a()) << 8) | u16::from(n);
                cpu.wz = address.wrapping_add(1);
                11
            }
            0xDB => {
                let n = fetch(cpu, mem);
                let address = (u16::from(cpu.a()) << 8) | u16::from(n);
                cpu.set_a(0xFF);
                cpu.wz = address.wrapping_add(1);
                11
            }
            0xD9 => {
                std::mem::swap(&mut cpu.bc, &mut cpu.bc_alt);
                std::mem::swap(&mut cpu.de, &mut cpu.de_alt);
                std::mem::swap(&mut cpu.hl, &mut cpu.hl_alt);
                4
            }
            0xE3 => {
                let sp = cpu.sp;
                let low = read_mem(mem, sp);
                let high = read_mem(mem, sp.wrapping_add(1));
                let stacked = u16::from(low) | (u16::from(high) << 8);
                cpu.wz = sp.wrapping_add(1);
                let value = cpu.hl;
                write_mem(mem, sp, value as u8);
                write_mem(mem, sp.wrapping_add(1), (value >> 8) as u8);
                cpu.hl = stacked;
                19
            }
            0xEB => {
                std::mem::swap(&mut cpu.de, &mut cpu.hl);
                4
            }
            0xF3 => {
                cpu.iff1 = false;
                cpu.iff2 = false;
                4
            }
            0xF9 => {
                cpu.sp = cpu.hl;
                6
            }
            0xFB => 4,
            _ => apply_control(cpu, mem, opcode),
        }
    }

    fn relative(cpu: &mut CpuImage, mem: &[u8; 0x400]) {
        let disp = fetch(cpu, mem).cast_signed();
        cpu.pc = cpu.pc.wrapping_add_signed(i16::from(disp));
        cpu.wz = cpu.pc;
    }

    fn apply_loads(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        let y = (opcode >> 3) & 7;
        match opcode & 7 {
            0 => {
                std::mem::swap(&mut cpu.af, &mut cpu.af_alt);
                4
            }
            1 => {
                let pair = y >> 1;
                if y & 1 == 0 {
                    let value = fetch_word(cpu, mem);
                    cpu.set_pair(pair, value);
                    10
                } else {
                    let hl = cpu.hl;
                    let value = cpu.pair(pair);
                    let sum = u32::from(hl) + u32::from(value);
                    let mut flags = cpu.f() & (0x80 | 0x40 | 0x04 | 0x28);
                    if (hl & 0x0FFF) + (value & 0x0FFF) > 0x0FFF {
                        flags |= 0x10;
                    }
                    if sum > 0xFFFF {
                        flags |= 0x01;
                    }
                    cpu.hl = sum as u16;
                    cpu.set_f(flags);
                    11
                }
            }
            2 => match y {
                0 | 2 => {
                    let address = if y == 0 { cpu.bc } else { cpu.de };
                    write_mem(mem, address, cpu.a());
                    cpu.wz = address.wrapping_add(1);
                    7
                }
                1 | 3 => {
                    let address = if y == 1 { cpu.bc } else { cpu.de };
                    cpu.set_a(read_mem(mem, address));
                    cpu.wz = address.wrapping_add(1);
                    7
                }
                4 => {
                    let address = fetch_word(cpu, mem);
                    write_mem(mem, address, cpu.hl as u8);
                    write_mem(mem, address.wrapping_add(1), (cpu.hl >> 8) as u8);
                    cpu.wz = address.wrapping_add(1);
                    16
                }
                5 => {
                    let address = fetch_word(cpu, mem);
                    let low = read_mem(mem, address);
                    let high = read_mem(mem, address.wrapping_add(1));
                    cpu.hl = u16::from(low) | (u16::from(high) << 8);
                    cpu.wz = address.wrapping_add(1);
                    16
                }
                6 => {
                    let address = fetch_word(cpu, mem);
                    write_mem(mem, address, cpu.a());
                    cpu.wz = address.wrapping_add(1);
                    13
                }
                _ => {
                    let address = fetch_word(cpu, mem);
                    cpu.set_a(read_mem(mem, address));
                    cpu.wz = address.wrapping_add(1);
                    13
                }
            },
            3 => {
                let pair = y >> 1;
                let value = cpu.pair(pair);
                let result = if y & 1 == 0 {
                    value.wrapping_add(1)
                } else {
                    value.wrapping_sub(1)
                };
                cpu.set_pair(pair, result);
                6
            }
            4 | 5 => {
                let value = read_reg(cpu, mem, y);
                let (result, flags) = if opcode & 7 == 4 {
                    inc8(value, cpu.f())
                } else {
                    dec8(value, cpu.f())
                };
                write_reg(cpu, mem, y, result);
                cpu.set_f(flags);
                if y == 6 { 11 } else { 4 }
            }
            6 => {
                let value = fetch(cpu, mem);
                write_reg(cpu, mem, y, value);
                if y == 6 { 10 } else { 7 }
            }
            _ => {
                let (value, flags) = match y {
                    0 => rotate_left_circular(cpu.a(), cpu.f()),
                    1 => rotate_right_circular(cpu.a(), cpu.f()),
                    2 => rotate_left(cpu.a(), cpu.f()),
                    3 => rotate_right(cpu.a(), cpu.f()),
                    4 => daa_flags(cpu.a(), cpu.f()),
                    5 => {
                        let result = !cpu.a();
                        let kept = cpu.f() & (0x80 | 0x40 | 0x04 | 0x01);
                        (result, kept | 0x10 | 0x02 | (result & 0x28))
                    }
                    6 => {
                        let kept = cpu.f() & (0x80 | 0x40 | 0x04);
                        (cpu.a(), kept | 0x01 | (cpu.a() & 0x28))
                    }
                    _ => {
                        let mut out = (cpu.f() & (0x80 | 0x40 | 0x04)) | (cpu.a() & 0x28);
                        if cpu.f() & 0x01 == 0 {
                            out |= 0x01;
                        } else {
                            out |= 0x10;
                        }
                        (cpu.a(), out)
                    }
                };
                cpu.set_a(value);
                cpu.set_f(flags);
                4
            }
        }
    }

    fn inc8(value: u8, flags: u8) -> (u8, u8) {
        let result = value.wrapping_add(1);
        let mut out = (flags & 0x01) | (result & 0x28);
        if result & 0x80 != 0 {
            out |= 0x80;
        }
        if result == 0 {
            out |= 0x40;
        }
        if value & 0x0F == 0x0F {
            out |= 0x10;
        }
        if value == 0x7F {
            out |= 0x04;
        }
        (result, out)
    }

    fn dec8(value: u8, flags: u8) -> (u8, u8) {
        let result = value.wrapping_sub(1);
        let mut out = (flags & 0x01) | (result & 0x28);
        if result & 0x80 != 0 {
            out |= 0x80;
        }
        if result == 0 {
            out |= 0x40;
        }
        if value & 0x0F == 0 {
            out |= 0x10;
        }
        if value == 0x80 {
            out |= 0x04;
        }
        out |= 0x02;
        (result, out)
    }

    fn keep_rotate(result: u8, flags: u8, carry: u8) -> u8 {
        (flags & (0x80 | 0x40 | 0x04)) | (result & 0x28) | carry
    }

    fn rotate_left_circular(a: u8, flags: u8) -> (u8, u8) {
        let carry = a >> 7;
        let result = (a << 1) | carry;
        (result, keep_rotate(result, flags, carry))
    }

    fn rotate_right_circular(a: u8, flags: u8) -> (u8, u8) {
        let carry = a & 0x01;
        let result = (a >> 1) | (carry << 7);
        (result, keep_rotate(result, flags, carry))
    }

    fn rotate_left(a: u8, flags: u8) -> (u8, u8) {
        let carry = a >> 7;
        let result = (a << 1) | (flags & 0x01);
        (result, keep_rotate(result, flags, carry))
    }

    fn rotate_right(a: u8, flags: u8) -> (u8, u8) {
        let carry = a & 0x01;
        let result = (a >> 1) | ((flags & 0x01) << 7);
        (result, keep_rotate(result, flags, carry))
    }

    fn daa_flags(a: u8, flags: u8) -> (u8, u8) {
        let subtract = flags & 0x02 != 0;
        let half = flags & 0x10 != 0;
        let mut carry = flags & 0x01 != 0;
        let mut adjust = 0u8;
        if subtract {
            if carry {
                adjust |= 0x60;
            }
            if half {
                adjust |= 0x06;
            }
        } else {
            if carry || a > 0x99 {
                adjust |= 0x60;
                carry = true;
            }
            if half || (a & 0x0F) > 0x09 {
                adjust |= 0x06;
            }
        }
        let result = if subtract {
            a.wrapping_sub(adjust)
        } else {
            a.wrapping_add(adjust)
        };
        let new_half = if subtract {
            half && (a & 0x0F) < 6
        } else {
            (a & 0x0F) + (adjust & 0x0F) > 0x0F
        };
        let mut out = (flags & 0x02) | (result & 0x28);
        if result & 0x80 != 0 {
            out |= 0x80;
        }
        if result == 0 {
            out |= 0x40;
        }
        if new_half {
            out |= 0x10;
        }
        if result.count_ones() % 2 == 0 {
            out |= 0x04;
        }
        if carry {
            out |= 0x01;
        }
        (result, out)
    }

    fn apply_control(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        let y = (opcode >> 3) & 7;
        match opcode {
            0xC3 => {
                let dest = fetch_word(cpu, mem);
                cpu.wz = dest;
                cpu.pc = dest;
                10
            }
            0xC9 => {
                cpu.pc = pop_word(cpu, mem);
                cpu.wz = cpu.pc;
                10
            }
            0xCD => {
                let dest = fetch_word(cpu, mem);
                let ret = cpu.pc;
                push_word(cpu, mem, ret);
                cpu.wz = dest;
                cpu.pc = dest;
                17
            }
            0xE9 => {
                cpu.wz = cpu.hl;
                cpu.pc = cpu.hl;
                4
            }
            _ if opcode & 7 == 0 => {
                if cond_met(cpu.f(), y) {
                    cpu.pc = pop_word(cpu, mem);
                    cpu.wz = cpu.pc;
                    11
                } else {
                    5
                }
            }
            _ if opcode & 7 == 1 => {
                let pair = y >> 1;
                let value = pop_word(cpu, mem);
                cpu.set_stack_pair(pair, value);
                10
            }
            _ if opcode & 7 == 2 => {
                let dest = fetch_word(cpu, mem);
                if cond_met(cpu.f(), y) {
                    cpu.wz = dest;
                    cpu.pc = dest;
                }
                10
            }
            _ if opcode & 7 == 4 => {
                let dest = fetch_word(cpu, mem);
                if cond_met(cpu.f(), y) {
                    let ret = cpu.pc;
                    push_word(cpu, mem, ret);
                    cpu.wz = dest;
                    cpu.pc = dest;
                    17
                } else {
                    10
                }
            }
            _ if opcode & 7 == 5 => {
                let pair = y >> 1;
                let value = cpu.stack_pair(pair);
                push_word(cpu, mem, value);
                11
            }
            _ => {
                let ret = cpu.pc;
                push_word(cpu, mem, ret);
                cpu.pc = u16::from(opcode & 0x38);
                cpu.wz = cpu.pc;
                11
            }
        }
    }

    fn apply_cb(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let value = read_reg(cpu, mem, z);
        let memory = z == 6;
        match x {
            0 => {
                let (result, flags) = shift8(y, value, cpu.f());
                write_reg(cpu, mem, z, result);
                cpu.set_f(flags);
            }
            1 => cpu.set_f(bit_flags(y, value, cpu.f(), memory, cpu.wz)),
            2 => write_reg(cpu, mem, z, value & !(1u8 << y)),
            _ => write_reg(cpu, mem, z, value | (1u8 << y)),
        }
        if !memory {
            8
        } else if x == 1 {
            12
        } else {
            15
        }
    }

    fn shift8(op: u8, value: u8, old: u8) -> (u8, u8) {
        let carry_in = (old & 0x01) != 0;
        let (result, carry) = match op {
            0 => (value.rotate_left(1), (value & 0x80) != 0),
            1 => (value.rotate_right(1), (value & 0x01) != 0),
            2 => (
                value.wrapping_shl(1) | u8::from(carry_in),
                (value & 0x80) != 0,
            ),
            3 => (
                (value >> 1) | (u8::from(carry_in) << 7),
                (value & 0x01) != 0,
            ),
            4 => (value.wrapping_shl(1), (value & 0x80) != 0),
            5 => ((value >> 1) | (value & 0x80), (value & 0x01) != 0),
            6 => (value.wrapping_shl(1) | 1, (value & 0x80) != 0),
            _ => (value >> 1, (value & 0x01) != 0),
        };
        let mut flags = result & 0x28;
        if result & 0x80 != 0 {
            flags |= 0x80;
        }
        if result == 0 {
            flags |= 0x40;
        }
        if result.count_ones().is_multiple_of(2) {
            flags |= 0x04;
        }
        if carry {
            flags |= 0x01;
        }
        (result, flags)
    }

    fn bit_flags(n: u8, value: u8, old: u8, memory: bool, wz: u16) -> u8 {
        let source = if memory { (wz >> 8) as u8 } else { value };
        let mut flags = (old & 0x01) | (source & 0x28) | 0x10;
        if (value & (1u8 << n)) == 0 {
            flags |= 0x40 | 0x04;
        }
        if n == 7 && (value & 0x80) != 0 {
            flags |= 0x80;
        }
        flags
    }

    fn apply_ed(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        match opcode {
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x78 => {
                let reg = (opcode >> 3) & 7;
                cpu.set_reg(reg, 0xFF);
                cpu.set_f(io_flags(0xFF, cpu.f()));
                12
            }
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x79 => 12,
            0x42 | 0x52 | 0x62 | 0x72 => sbc16(cpu, cpu.pair((opcode >> 4) & 3)),
            0x4A | 0x5A | 0x6A | 0x7A => adc16(cpu, cpu.pair((opcode >> 4) & 3)),
            0x43 | 0x53 | 0x63 | 0x73 => {
                let address = fetch_word(cpu, mem);
                let value = cpu.pair((opcode >> 4) & 3);
                write_mem(mem, address, value as u8);
                write_mem(mem, address.wrapping_add(1), (value >> 8) as u8);
                cpu.wz = address.wrapping_add(1);
                20
            }
            0x4B | 0x5B | 0x6B | 0x7B => {
                let address = fetch_word(cpu, mem);
                let low = read_mem(mem, address);
                let high = read_mem(mem, address.wrapping_add(1));
                cpu.set_pair((opcode >> 4) & 3, u16::from(low) | (u16::from(high) << 8));
                cpu.wz = address.wrapping_add(1);
                20
            }
            0x44 | 0x4C | 0x54 | 0x5C | 0x64 | 0x6C | 0x74 | 0x7C => {
                let (result, flags) = sub_flags(0, cpu.a(), 0);
                cpu.set_a(result);
                cpu.set_f(flags);
                8
            }
            0x45 | 0x55 | 0x65 | 0x75 | 0x4D | 0x5D | 0x6D | 0x7D => {
                cpu.pc = pop_word(cpu, mem);
                cpu.wz = cpu.pc;
                cpu.iff1 = cpu.iff2;
                14
            }
            0x46 | 0x4E | 0x66 | 0x6E => {
                cpu.im = 0;
                8
            }
            0x56 | 0x76 => {
                cpu.im = 1;
                8
            }
            0x5E | 0x7E => {
                cpu.im = 2;
                8
            }
            0x70 => {
                cpu.set_f(io_flags(0xFF, cpu.f()));
                12
            }
            0x71 | 0x77 | 0x7F => {
                if opcode == 0x71 {
                    12
                } else {
                    8
                }
            }
            0x47 => {
                cpu.i = cpu.a();
                9
            }
            0x4F => {
                cpu.r = cpu.a();
                9
            }
            0x57 => ld_a_special(cpu, cpu.i),
            0x5F => ld_a_special(cpu, cpu.r),
            0x67 | 0x6F => nibble_rotate(cpu, mem, opcode == 0x6F),
            0xA0 | 0xA8 | 0xB0 | 0xB8 => block_ld(cpu, mem, opcode),
            0xA1 | 0xA9 | 0xB1 | 0xB9 => block_cp(cpu, mem, opcode),
            0xA2 | 0xAA | 0xB2 | 0xBA => block_in(cpu, mem, opcode),
            0xA3 | 0xAB | 0xB3 | 0xBB => block_out(cpu, mem, opcode),
            _ => 8,
        }
    }

    fn io_flags(value: u8, old: u8) -> u8 {
        let mut flags = (old & 0x01) | (value & 0x28);
        if value & 0x80 != 0 {
            flags |= 0x80;
        }
        if value == 0 {
            flags |= 0x40;
        }
        if value.count_ones().is_multiple_of(2) {
            flags |= 0x04;
        }
        flags
    }

    fn sbc16(cpu: &mut CpuImage, value: u16) -> u32 {
        let hl = cpu.hl;
        let carry = u16::from((cpu.f() & 0x01) != 0);
        let result = hl.wrapping_sub(value).wrapping_sub(carry);
        let mut flags = cpu.f() & 0x28;
        if result & 0x8000 != 0 {
            flags |= 0x80;
        }
        if result == 0 {
            flags |= 0x40;
        }
        if (hl & 0x0FFF) < (value & 0x0FFF) + carry {
            flags |= 0x10;
        }
        if ((hl ^ value) & (hl ^ result) & 0x8000) != 0 {
            flags |= 0x04;
        }
        flags |= 0x02;
        if u32::from(hl) < u32::from(value) + u32::from(carry) {
            flags |= 0x01;
        }
        cpu.hl = result;
        cpu.set_f(flags);
        15
    }

    fn adc16(cpu: &mut CpuImage, value: u16) -> u32 {
        let hl = cpu.hl;
        let carry = u16::from((cpu.f() & 0x01) != 0);
        let sum = u32::from(hl) + u32::from(value) + u32::from(carry);
        let result = sum as u16;
        let mut flags = cpu.f() & 0x28;
        if result & 0x8000 != 0 {
            flags |= 0x80;
        }
        if result == 0 {
            flags |= 0x40;
        }
        if (hl & 0x0FFF) + (value & 0x0FFF) + carry > 0x0FFF {
            flags |= 0x10;
        }
        if ((hl ^ result) & (value ^ result) & 0x8000) != 0 {
            flags |= 0x04;
        }
        if sum > 0xFFFF {
            flags |= 0x01;
        }
        cpu.hl = result;
        cpu.set_f(flags);
        15
    }

    fn ld_a_special(cpu: &mut CpuImage, value: u8) -> u32 {
        let mut flags = (cpu.f() & 0x01) | (value & 0x28);
        if value & 0x80 != 0 {
            flags |= 0x80;
        }
        if value == 0 {
            flags |= 0x40;
        }
        if cpu.iff2 {
            flags |= 0x04;
        }
        cpu.set_a(value);
        cpu.set_f(flags);
        9
    }

    fn nibble_rotate(cpu: &mut CpuImage, mem: &mut [u8; 0x400], left: bool) -> u32 {
        let a = cpu.a();
        let byte = read_mem(mem, cpu.hl);
        let (new_a, new_mem) = if left {
            ((a & 0xF0) | (byte >> 4), byte.wrapping_shl(4) | (a & 0x0F))
        } else {
            (
                (a & 0xF0) | (byte & 0x0F),
                (a & 0x0F).wrapping_shl(4) | (byte >> 4),
            )
        };
        write_mem(mem, cpu.hl, new_mem);
        cpu.set_a(new_a);
        cpu.set_f(io_flags(new_a, cpu.f()));
        18
    }

    fn block_step(opcode: u8) -> i16 {
        if opcode & 0x08 == 0 { 1 } else { -1 }
    }

    fn block_ld(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        let byte = read_mem(mem, cpu.hl);
        write_mem(mem, cpu.de, byte);
        let step = block_step(opcode);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        cpu.de = cpu.de.wrapping_add_signed(step);
        cpu.bc = cpu.bc.wrapping_sub(1);
        let mut flags = cpu.f() & (0x80 | 0x40 | 0x01 | 0x28);
        if cpu.bc != 0 {
            flags |= 0x04;
        }
        cpu.set_f(flags);
        if opcode & 0x10 != 0 && cpu.bc != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_cp(cpu: &mut CpuImage, mem: &[u8; 0x400], opcode: u8) -> u32 {
        let value = read_mem(mem, cpu.hl);
        let a = cpu.a();
        let result = a.wrapping_sub(value);
        let step = block_step(opcode);
        cpu.hl = cpu.hl.wrapping_add_signed(step);
        cpu.bc = cpu.bc.wrapping_sub(1);
        let mut flags = cpu.f() & (0x01 | 0x28);
        if result & 0x80 != 0 {
            flags |= 0x80;
        }
        if result == 0 {
            flags |= 0x40;
        }
        if (a & 0x0F) < (value & 0x0F) {
            flags |= 0x10;
        }
        if cpu.bc != 0 {
            flags |= 0x04;
        }
        flags |= 0x02;
        cpu.set_f(flags);
        if opcode & 0x10 != 0 && cpu.bc != 0 && flags & 0x40 == 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_io_flags(cpu: &mut CpuImage, b: u8) {
        let mut flags = cpu.f() & (0x80 | 0x10 | 0x04 | 0x01 | 0x28);
        if b == 0 {
            flags |= 0x40;
        }
        cpu.set_f(flags | 0x02);
    }

    fn block_in(cpu: &mut CpuImage, mem: &mut [u8; 0x400], opcode: u8) -> u32 {
        write_mem(mem, cpu.hl, 0xFF);
        let b = cpu.reg(0).wrapping_sub(1);
        cpu.set_reg(0, b);
        cpu.hl = cpu.hl.wrapping_add_signed(block_step(opcode));
        block_io_flags(cpu, b);
        if opcode & 0x10 != 0 && b != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn block_out(cpu: &mut CpuImage, mem: &[u8; 0x400], opcode: u8) -> u32 {
        let _value = read_mem(mem, cpu.hl);
        let b = cpu.reg(0).wrapping_sub(1);
        cpu.set_reg(0, b);
        cpu.hl = cpu.hl.wrapping_add_signed(block_step(opcode));
        block_io_flags(cpu, b);
        if opcode & 0x10 != 0 && b != 0 {
            cpu.pc = cpu.pc.wrapping_sub(2);
            21
        } else {
            16
        }
    }

    fn assert_coverage(
        label: &str,
        cpu: &Z80,
        bus: &Rc<RefCell<Bus>>,
        expected: &CpuImage,
        mem: &[u8; 0x400],
    ) {
        assert_eq!(image_of(cpu), *expected, "{label}");
        let mut got = [0u8; 0x400];
        for (address, byte) in got.iter_mut().enumerate() {
            *byte = bus.borrow_mut().read(address as u16);
        }
        assert_eq!(got, *mem, "{label} memory");
    }

    #[test]
    fn every_table_entry_matches_the_register_file_wz_and_cycles() {
        for opcode in 0u16..=255 {
            let opcode = opcode as u8;
            let (cpu, bus, cycles) = step_bytes(&[opcode, 0x00, 0x01], plant_coverage);
            let (expected, mem, expected_cycles) = model_primary(opcode);
            assert_eq!(cycles, expected_cycles, "primary {opcode:#04x}");
            assert_coverage(
                &format!("primary {opcode:#04x}"),
                &cpu,
                &bus,
                &expected,
                &mem,
            );
        }
        for opcode in 0u16..=255 {
            let opcode = opcode as u8;
            let (cpu, bus, cycles) = step_bytes(&[0xCB, opcode], plant_coverage);
            let (expected, mem, expected_cycles) = model_cb(opcode);
            assert_eq!(cycles, expected_cycles, "cb {opcode:#04x}");
            assert_coverage(&format!("cb {opcode:#04x}"), &cpu, &bus, &expected, &mem);
        }
        for opcode in 0u16..=255 {
            let opcode = opcode as u8;
            let (cpu, bus, cycles) = step_bytes(&[0xED, opcode, 0x00, 0x01], plant_coverage);
            let (expected, mem, expected_cycles) = model_ed(opcode);
            assert_eq!(cycles, expected_cycles, "ed {opcode:#04x}");
            assert_coverage(&format!("ed {opcode:#04x}"), &cpu, &bus, &expected, &mem);
        }
    }
}
