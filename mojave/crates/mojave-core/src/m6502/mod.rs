//! MOS 6502. Addressing, dispatch, loads, stores, transfers, ALU, compare, `BIT`,
//! increment, decrement, shifts, jumps, branches, stack, flags, interrupts, and
//! the unofficial NMOS opcodes are real.

use crate::{Cpu, Register, SharedBus};

mod alu;
mod official;
mod table;
mod unofficial;

/// One of the thirteen operand forms. Opcode tasks are what call it.
#[derive(Clone, Copy)]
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
struct Operand {
    address: u16,
    extra: u32,
}

const FLAG_N: u8 = 0x80;
const FLAG_V: u8 = 0x40;
const FLAG_B: u8 = 0x10;
const FLAG_D: u8 = 0x08;
const FLAG_I: u8 = 0x04;
const FLAG_Z: u8 = 0x02;
const FLAG_C: u8 = 0x01;

fn push(cpu: &mut M6502, value: u8) {
    cpu.write_byte(0x0100 | u16::from(cpu.sp), value);
    cpu.sp = cpu.sp.wrapping_sub(1);
}

fn pull(cpu: &mut M6502) -> u8 {
    cpu.sp = cpu.sp.wrapping_add(1);
    cpu.read_byte(0x0100 | u16::from(cpu.sp))
}

fn service(cpu: &mut M6502, vector: u16, break_bit: bool) {
    push(cpu, (cpu.pc >> 8) as u8);
    push(cpu, cpu.pc as u8);
    let mut status = cpu.p | 0x20;
    if break_bit {
        status |= FLAG_B;
    } else {
        status &= !FLAG_B;
    }
    push(cpu, status);
    cpu.p = (cpu.p | FLAG_I | 0x20) & !FLAG_B;
    let low = cpu.read_byte(vector);
    let high = cpu.read_byte(vector.wrapping_add(1));
    cpu.pc = u16::from(low) | (u16::from(high) << 8);
}

fn brk(cpu: &mut M6502) -> u32 {
    let _padding = cpu.fetch();
    service(cpu, 0xFFFE, true);
    7
}

fn rti(cpu: &mut M6502) -> u32 {
    let pulled = pull(cpu);
    cpu.p = (pulled | 0x20) & !FLAG_B;
    let low = u16::from(pull(cpu));
    let high = u16::from(pull(cpu));
    cpu.pc = low | (high << 8);
    6
}

fn take_interrupt(cpu: &mut M6502) -> Option<u32> {
    if cpu.nmi_pending {
        cpu.nmi_pending = false;
        service(cpu, 0xFFFA, false);
        return Some(7);
    }
    if cpu.irq && (cpu.p & FLAG_I) == 0 {
        service(cpu, 0xFFFE, false);
        return Some(7);
    }
    None
}

/// 6502 register file and `step`.
pub struct M6502 {
    bus: Option<SharedBus>,
    pages: crate::cpu::PageTable,
    a: u8,
    x: u8,
    y: u8,
    sp: u8,
    p: u8,
    pc: u16,
    opcode: u8,
    irq: bool,
    nmi: bool,
    nmi_pending: bool,
    halted: bool,
    address_mask: u16,
    /// When false, `SED` leaves `D` clear and ADC/SBC stay binary (NES).
    decimal_enabled: bool,
}

impl M6502 {
    /// Registers at zero. `P` bit 5 is already 1. The reset vector is unread.
    pub fn new() -> Self {
        Self::with_address_mask(0xFFFF)
    }

    /// Same as [`Self::new`], with decimal mode forced off.
    pub fn without_decimal_mode() -> Self {
        let mut cpu = Self::new();
        cpu.decimal_enabled = false;
        cpu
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
            opcode: 0,
            irq: false,
            nmi: false,
            nmi_pending: false,
            halted: false,
            address_mask,
            decimal_enabled: true,
        }
    }

    pub(crate) fn decimal_enabled(&self) -> bool {
        self.decimal_enabled
    }

    /// Level of the external IRQ line. Spec `005` is what acts on it.
    pub fn set_irq(&mut self, active: bool) {
        self.irq = active;
    }

    /// Level of the external NMI line. A rising edge stays pending until the next instruction boundary.
    pub fn set_nmi(&mut self, active: bool) {
        if active && !self.nmi {
            self.nmi_pending = true;
        }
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
        self.nmi_pending = false;
        self.halted = false;
        self.update_page_table();
        let low = self.read_byte(0xFFFC);
        let high = self.read_byte(0xFFFD);
        self.pc = u16::from(low) | (u16::from(high) << 8);
    }

    fn halted(&self) -> bool {
        self.halted
    }

    fn step(&mut self) -> u32 {
        if self.halted {
            return 2;
        }
        if let Some(cycles) = take_interrupt(self) {
            return cycles;
        }
        let opcode = self.read_byte(self.pc);
        self.pc = self.pc.wrapping_add(1);
        self.opcode = opcode;
        table::TABLE[usize::from(opcode)](self)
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

    fn set_int(&mut self, active: bool) {
        self.set_irq(active);
    }

    fn int_line(&self) -> bool {
        self.irq
    }

    fn set_nmi(&mut self, active: bool) {
        M6502::set_nmi(self, active);
    }

    fn nmi_line(&self) -> bool {
        self.nmi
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
mod tests;
