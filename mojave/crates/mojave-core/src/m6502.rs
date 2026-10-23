//! MOS 6502. Addressing, dispatch, loads, stores, transfers, ALU, compare, `BIT`,
//! increment, decrement, shifts, jumps, branches, flags, interrupts, and the
//! unofficial NMOS opcodes are real.
//!
//! `PHA`, `PHP`, `PLA`, and `PLP` keep the placeholder effect.

use crate::{Cpu, Register, SharedBus};

/// One of the thirteen operand forms. Opcode tasks are what call it.
#[allow(dead_code)]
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
#[allow(dead_code)]
struct Operand {
    address: u16,
    extra: u32,
}

type Handler = fn(&mut M6502) -> u32;

const FLAG_N: u8 = 0x80;
const FLAG_V: u8 = 0x40;
const FLAG_B: u8 = 0x10;
const FLAG_D: u8 = 0x08;
const FLAG_I: u8 = 0x04;
const FLAG_Z: u8 = 0x02;
const FLAG_C: u8 = 0x01;

fn nop(_cpu: &mut M6502) -> u32 {
    2
}

fn load(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0xA9 | 0xA2 | 0xA0 => (AddressMode::Immediate, 2),
        0xA4..=0xA6 => (AddressMode::ZeroPage, 3),
        0xB5 | 0xB4 => (AddressMode::ZeroPageX, 4),
        0xB6 => (AddressMode::ZeroPageY, 4),
        0xAC..=0xAE => (AddressMode::Absolute, 4),
        0xBD | 0xBC => (AddressMode::AbsoluteX, 4),
        0xB9 | 0xBE => (AddressMode::AbsoluteY, 4),
        0xA1 => (AddressMode::IndexedIndirect, 6),
        0xB1 => (AddressMode::IndirectIndexed, 5),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, false);
    let value = if matches!(mode, AddressMode::Immediate) {
        operand.address as u8
    } else {
        cpu.read_byte(operand.address)
    };
    match cpu.opcode {
        0xA2 | 0xA6 | 0xAE | 0xB6 | 0xBE => cpu.x = value,
        0xA0 | 0xA4 | 0xAC | 0xB4 | 0xBC => cpu.y = value,
        _ => cpu.a = value,
    }
    set_nz(cpu, value);
    base + operand.extra
}

fn store(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0x84..=0x86 => (AddressMode::ZeroPage, 3),
        0x95 | 0x94 => (AddressMode::ZeroPageX, 4),
        0x96 => (AddressMode::ZeroPageY, 4),
        0x8C..=0x8E => (AddressMode::Absolute, 4),
        0x9D => (AddressMode::AbsoluteX, 5),
        0x99 => (AddressMode::AbsoluteY, 5),
        0x81 => (AddressMode::IndexedIndirect, 6),
        0x91 => (AddressMode::IndirectIndexed, 6),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, true);
    let value = match cpu.opcode {
        0x86 | 0x96 | 0x8E => cpu.x,
        0x84 | 0x94 | 0x8C => cpu.y,
        _ => cpu.a,
    };
    cpu.write_byte(operand.address, value);
    base + operand.extra
}

fn transfer(cpu: &mut M6502) -> u32 {
    match cpu.opcode {
        0xAA => {
            cpu.x = cpu.a;
            set_nz(cpu, cpu.x);
        }
        0xA8 => {
            cpu.y = cpu.a;
            set_nz(cpu, cpu.y);
        }
        0x8A => {
            cpu.a = cpu.x;
            set_nz(cpu, cpu.a);
        }
        0x98 => {
            cpu.a = cpu.y;
            set_nz(cpu, cpu.a);
        }
        0xBA => {
            cpu.x = cpu.sp;
            set_nz(cpu, cpu.x);
        }
        0x9A => cpu.sp = cpu.x,
        _ => {}
    }
    2
}

fn set_nz(cpu: &mut M6502, value: u8) {
    cpu.p &= !(FLAG_N | FLAG_Z);
    if value & FLAG_N != 0 {
        cpu.p |= FLAG_N;
    }
    if value == 0 {
        cpu.p |= FLAG_Z;
    }
}

fn alu(cpu: &mut M6502) -> u32 {
    let (mode, base) = if cpu.opcode == 0xEB {
        (AddressMode::Immediate, 2)
    } else {
        match cpu.opcode & 0x1F {
            0x09 => (AddressMode::Immediate, 2),
            0x05 => (AddressMode::ZeroPage, 3),
            0x15 => (AddressMode::ZeroPageX, 4),
            0x0D => (AddressMode::Absolute, 4),
            0x1D => (AddressMode::AbsoluteX, 4),
            0x19 => (AddressMode::AbsoluteY, 4),
            0x01 => (AddressMode::IndexedIndirect, 6),
            0x11 => (AddressMode::IndirectIndexed, 5),
            _ => (AddressMode::Implied, 2),
        }
    };
    let operand = cpu.operand(mode, false);
    let value = if matches!(mode, AddressMode::Immediate) {
        operand.address as u8
    } else {
        cpu.read_byte(operand.address)
    };
    match cpu.opcode & 0xE0 {
        0x20 => {
            cpu.a &= value;
            set_nz(cpu, cpu.a);
        }
        0x00 => {
            cpu.a |= value;
            set_nz(cpu, cpu.a);
        }
        0x40 => {
            cpu.a ^= value;
            set_nz(cpu, cpu.a);
        }
        0x60 => add_operand(cpu, value, false),
        0xE0 => add_operand(cpu, value, true),
        _ => {}
    }
    base + operand.extra
}

fn add_operand(cpu: &mut M6502, value: u8, subtract: bool) {
    let original = cpu.a;
    let carry = cpu.p & FLAG_C;
    if subtract {
        binary_add(cpu, !value);
        if (cpu.p & FLAG_D) != 0 {
            cpu.a = decimal_sbc(original, value, carry);
        }
        return;
    }
    if (cpu.p & FLAG_D) != 0 {
        decimal_adc(cpu, value);
        return;
    }
    binary_add(cpu, value);
}

/// NMOS decimal add. `N` and `V` come from the low-nibble adjustment, before `+ $60`.
/// `Z` comes from the binary sum. `C` and `A` come from the full decimal adjust.
fn decimal_adc(cpu: &mut M6502, value: u8) {
    let carry = u16::from(cpu.p & FLAG_C);
    let mut low = u16::from(cpu.a & 0x0F) + u16::from(value & 0x0F) + carry;
    if low >= 0x0A {
        low = ((low + 0x06) & 0x0F) + 0x10;
    }
    let mut sum = u16::from(cpu.a & 0xF0) + u16::from(value & 0xF0) + low;
    let carry_out = sum >= 0xA0;
    if carry_out {
        sum += 0x60;
    }
    let high_a = i32::from((cpu.a & 0xF0) as i8);
    let high_b = i32::from((value & 0xF0) as i8);
    let intermediate = high_a + high_b + i32::from(low);
    let binary = cpu.a.wrapping_add(value).wrapping_add(cpu.p & FLAG_C);
    cpu.a = sum as u8;
    cpu.p &= !(FLAG_N | FLAG_V | FLAG_Z | FLAG_C);
    if (intermediate & i32::from(FLAG_N)) != 0 {
        cpu.p |= FLAG_N;
    }
    if !(-128..=127).contains(&intermediate) {
        cpu.p |= FLAG_V;
    }
    if binary == 0 {
        cpu.p |= FLAG_Z;
    }
    if carry_out {
        cpu.p |= FLAG_C;
    }
}

fn decimal_sbc(a: u8, value: u8, carry: u8) -> u8 {
    let mut low = i32::from(a & 0x0F) - i32::from(value & 0x0F) + i32::from(carry) - 1;
    if low < 0 {
        low = ((low - 0x06) & 0x0F) - 0x10;
    }
    let mut sum = i32::from(a & 0xF0) - i32::from(value & 0xF0) + low;
    if sum < 0 {
        sum -= 0x60;
    }
    sum as u8
}

fn binary_add(cpu: &mut M6502, value: u8) {
    let sum = u16::from(cpu.a) + u16::from(value) + u16::from(cpu.p & FLAG_C);
    let result = sum as u8;
    let overflow = ((cpu.a ^ result) & (value ^ result) & FLAG_N) != 0;
    cpu.a = result;
    cpu.p &= !(FLAG_N | FLAG_V | FLAG_Z | FLAG_C);
    if result & FLAG_N != 0 {
        cpu.p |= FLAG_N;
    }
    if result == 0 {
        cpu.p |= FLAG_Z;
    }
    if overflow {
        cpu.p |= FLAG_V;
    }
    if sum > 0xFF {
        cpu.p |= FLAG_C;
    }
}

fn compare(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0xC0 | 0xC9 | 0xE0 => (AddressMode::Immediate, 2),
        0xC4 | 0xC5 | 0xE4 => (AddressMode::ZeroPage, 3),
        0xD5 => (AddressMode::ZeroPageX, 4),
        0xCC | 0xCD | 0xEC => (AddressMode::Absolute, 4),
        0xDD => (AddressMode::AbsoluteX, 4),
        0xD9 => (AddressMode::AbsoluteY, 4),
        0xC1 => (AddressMode::IndexedIndirect, 6),
        0xD1 => (AddressMode::IndirectIndexed, 5),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, false);
    let value = if matches!(mode, AddressMode::Immediate) {
        operand.address as u8
    } else {
        cpu.read_byte(operand.address)
    };
    let register = match cpu.opcode {
        0xE0 | 0xE4 | 0xEC => cpu.x,
        0xC0 | 0xC4 | 0xCC => cpu.y,
        _ => cpu.a,
    };
    set_compare(cpu, register, value);
    base + operand.extra
}

fn set_compare(cpu: &mut M6502, register: u8, value: u8) {
    let difference = register.wrapping_sub(value);
    cpu.p &= !(FLAG_N | FLAG_Z | FLAG_C);
    if (difference & FLAG_N) != 0 {
        cpu.p |= FLAG_N;
    }
    if difference == 0 {
        cpu.p |= FLAG_Z;
    }
    if register >= value {
        cpu.p |= FLAG_C;
    }
}

fn set_carry(cpu: &mut M6502, carry: bool) {
    cpu.p &= !FLAG_C;
    if carry {
        cpu.p |= FLAG_C;
    }
}

fn bit(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0x24 => (AddressMode::ZeroPage, 3),
        _ => (AddressMode::Absolute, 4),
    };
    let operand = cpu.operand(mode, false);
    let value = cpu.read_byte(operand.address);
    cpu.p &= !(FLAG_N | FLAG_V | FLAG_Z);
    if value & FLAG_N != 0 {
        cpu.p |= FLAG_N;
    }
    if value & FLAG_V != 0 {
        cpu.p |= FLAG_V;
    }
    if (cpu.a & value) == 0 {
        cpu.p |= FLAG_Z;
    }
    base + operand.extra
}

/// `INC` and `DEC` set `N` and `Z` from the written byte. `C` stays.
fn inc_dec(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0xC6 | 0xE6 => (AddressMode::ZeroPage, 5),
        0xD6 | 0xF6 => (AddressMode::ZeroPageX, 6),
        0xCE | 0xEE => (AddressMode::Absolute, 6),
        0xDE | 0xFE => (AddressMode::AbsoluteX, 7),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, true);
    let increment = matches!(cpu.opcode, 0xC8 | 0xE6 | 0xE8 | 0xEE | 0xF6 | 0xFE);
    let value = match cpu.opcode {
        0xE8 | 0xCA => cpu.x,
        0xC8 | 0x88 => cpu.y,
        _ => cpu.read_byte(operand.address),
    };
    let result = if increment {
        value.wrapping_add(1)
    } else {
        value.wrapping_sub(1)
    };
    match cpu.opcode {
        0xE8 | 0xCA => cpu.x = result,
        0xC8 | 0x88 => cpu.y = result,
        _ => cpu.write_byte(operand.address, result),
    }
    set_nz(cpu, result);
    base + operand.extra
}

fn shift(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode & 0x1F {
        0x0A => (AddressMode::Accumulator, 2),
        0x06 => (AddressMode::ZeroPage, 5),
        0x16 => (AddressMode::ZeroPageX, 6),
        0x0E => (AddressMode::Absolute, 6),
        0x1E => (AddressMode::AbsoluteX, 7),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, true);
    let value = if matches!(mode, AddressMode::Accumulator) {
        cpu.a
    } else {
        cpu.read_byte(operand.address)
    };
    let carry_in = cpu.p & FLAG_C;
    let (result, carry_out) = match cpu.opcode & 0xE0 {
        0x20 => ((value << 1) | carry_in, (value & FLAG_N) != 0),
        0x40 => (value >> 1, (value & FLAG_C) != 0),
        0x60 => ((value >> 1) | (carry_in << 7), (value & FLAG_C) != 0),
        _ => (value << 1, (value & FLAG_N) != 0),
    };
    if matches!(mode, AddressMode::Accumulator) {
        cpu.a = result;
    } else {
        cpu.write_byte(operand.address, result);
    }
    set_nz(cpu, result);
    cpu.p &= !FLAG_C;
    if carry_out {
        cpu.p |= FLAG_C;
    }
    base + operand.extra
}

fn push(cpu: &mut M6502, value: u8) {
    cpu.write_byte(0x0100 | u16::from(cpu.sp), value);
    cpu.sp = cpu.sp.wrapping_sub(1);
}

fn pull(cpu: &mut M6502) -> u8 {
    cpu.sp = cpu.sp.wrapping_add(1);
    cpu.read_byte(0x0100 | u16::from(cpu.sp))
}

fn jump(cpu: &mut M6502) -> u32 {
    match cpu.opcode {
        0x4C => {
            cpu.pc = cpu.operand(AddressMode::Absolute, false).address;
            3
        }
        0x6C => {
            cpu.pc = cpu.operand(AddressMode::Indirect, false).address;
            5
        }
        0x20 => {
            let target = cpu.operand(AddressMode::Absolute, false).address;
            let return_at = cpu.pc.wrapping_sub(1);
            push(cpu, (return_at >> 8) as u8);
            push(cpu, return_at as u8);
            cpu.pc = target;
            6
        }
        0x60 => {
            let low = u16::from(pull(cpu));
            let high = u16::from(pull(cpu));
            cpu.pc = (low | (high << 8)).wrapping_add(1);
            6
        }
        _ => 2,
    }
}

fn branch(cpu: &mut M6502) -> u32 {
    let taken = match cpu.opcode {
        0x10 => (cpu.p & FLAG_N) == 0,
        0x30 => (cpu.p & FLAG_N) != 0,
        0x50 => (cpu.p & FLAG_V) == 0,
        0x70 => (cpu.p & FLAG_V) != 0,
        0x90 => (cpu.p & FLAG_C) == 0,
        0xB0 => (cpu.p & FLAG_C) != 0,
        0xD0 => (cpu.p & FLAG_Z) == 0,
        0xF0 => (cpu.p & FLAG_Z) != 0,
        _ => false,
    };
    let operand = cpu.operand(AddressMode::Relative, false);
    if !taken {
        return 2;
    }
    let crossed = (cpu.pc ^ operand.address) & 0xFF00 != 0;
    cpu.pc = operand.address;
    if crossed { 4 } else { 3 }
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

fn flag(cpu: &mut M6502) -> u32 {
    match cpu.opcode {
        0x18 => cpu.p &= !FLAG_C,
        0x38 => cpu.p |= FLAG_C,
        0x58 => cpu.p &= !FLAG_I,
        0x78 => cpu.p |= FLAG_I,
        0xB8 => cpu.p &= !FLAG_V,
        0xD8 => cpu.p &= !FLAG_D,
        0xF8 => cpu.p |= FLAG_D,
        _ => {}
    }
    2
}

fn stack(_cpu: &mut M6502) -> u32 {
    2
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

fn rmw_alu(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode & 0x1F {
        0x03 => (AddressMode::IndexedIndirect, 8),
        0x07 => (AddressMode::ZeroPage, 5),
        0x0F => (AddressMode::Absolute, 6),
        0x13 => (AddressMode::IndirectIndexed, 8),
        0x17 => (AddressMode::ZeroPageX, 6),
        0x1B => (AddressMode::AbsoluteY, 7),
        _ => (AddressMode::AbsoluteX, 7),
    };
    let operand = cpu.operand(mode, true);
    let value = cpu.read_byte(operand.address);
    let carry_in = cpu.p & FLAG_C;
    match cpu.opcode & 0xE0 {
        0x00 => {
            let result = value << 1;
            cpu.write_byte(operand.address, result);
            cpu.a |= result;
            set_nz(cpu, cpu.a);
            set_carry(cpu, (value & FLAG_N) != 0);
        }
        0x20 => {
            let result = (value << 1) | carry_in;
            cpu.write_byte(operand.address, result);
            cpu.a &= result;
            set_nz(cpu, cpu.a);
            set_carry(cpu, (value & FLAG_N) != 0);
        }
        0x40 => {
            let result = value >> 1;
            cpu.write_byte(operand.address, result);
            cpu.a ^= result;
            set_nz(cpu, cpu.a);
            set_carry(cpu, (value & FLAG_C) != 0);
        }
        0x60 => {
            let rotated = (value >> 1) | (carry_in << 7);
            cpu.write_byte(operand.address, rotated);
            set_carry(cpu, (value & FLAG_C) != 0);
            add_operand(cpu, rotated, false);
        }
        0xC0 => {
            let result = value.wrapping_sub(1);
            cpu.write_byte(operand.address, result);
            set_compare(cpu, cpu.a, result);
        }
        _ => {
            let result = value.wrapping_add(1);
            cpu.write_byte(operand.address, result);
            add_operand(cpu, result, true);
        }
    }
    base
}

fn unofficial_nop(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 => (AddressMode::Immediate, 2),
        0x04 | 0x44 | 0x64 => (AddressMode::ZeroPage, 3),
        0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 => (AddressMode::ZeroPageX, 4),
        0x0C => (AddressMode::Absolute, 4),
        0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC => (AddressMode::AbsoluteX, 4),
        _ => (AddressMode::Implied, 2),
    };
    let operand = cpu.operand(mode, false);
    if !matches!(mode, AddressMode::Implied | AddressMode::Immediate) {
        let _ = cpu.read_byte(operand.address);
    }
    base + operand.extra
}

fn kil(cpu: &mut M6502) -> u32 {
    cpu.pc = cpu.pc.wrapping_sub(1);
    cpu.halted = true;
    2
}

fn lax(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0xA7 => (AddressMode::ZeroPage, 3),
        0xB7 => (AddressMode::ZeroPageY, 4),
        0xAF => (AddressMode::Absolute, 4),
        0xBF => (AddressMode::AbsoluteY, 4),
        0xA3 => (AddressMode::IndexedIndirect, 6),
        _ => (AddressMode::IndirectIndexed, 5),
    };
    let operand = cpu.operand(mode, false);
    let value = cpu.read_byte(operand.address);
    cpu.a = value;
    cpu.x = value;
    set_nz(cpu, value);
    base + operand.extra
}

fn sax(cpu: &mut M6502) -> u32 {
    let (mode, base) = match cpu.opcode {
        0x87 => (AddressMode::ZeroPage, 3),
        0x97 => (AddressMode::ZeroPageY, 4),
        0x8F => (AddressMode::Absolute, 4),
        _ => (AddressMode::IndexedIndirect, 6),
    };
    let operand = cpu.operand(mode, true);
    cpu.write_byte(operand.address, cpu.a & cpu.x);
    base
}

fn anc(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    cpu.a &= value;
    set_nz(cpu, cpu.a);
    set_carry(cpu, (cpu.a & FLAG_N) != 0);
    2
}

fn alr(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let anded = cpu.a & value;
    cpu.a = anded >> 1;
    set_nz(cpu, cpu.a);
    set_carry(cpu, (anded & FLAG_C) != 0);
    2
}

fn arr(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let anded = cpu.a & value;
    let result = (anded >> 1) | ((cpu.p & FLAG_C) << 7);
    cpu.a = result;
    let bit6 = (result & 0x40) != 0;
    let bit5 = (result & 0x20) != 0;
    set_nz(cpu, result);
    set_carry(cpu, bit6);
    cpu.p &= !FLAG_V;
    if bit6 != bit5 {
        cpu.p |= FLAG_V;
    }
    2
}

fn axs(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let combined = cpu.a & cpu.x;
    set_compare(cpu, combined, value);
    cpu.x = combined.wrapping_sub(value);
    2
}

fn las(cpu: &mut M6502) -> u32 {
    let operand = cpu.operand(AddressMode::AbsoluteY, false);
    let value = cpu.read_byte(operand.address) & cpu.sp;
    cpu.a = value;
    cpu.x = value;
    cpu.sp = value;
    set_nz(cpu, value);
    4 + operand.extra
}

fn high_store(cpu: &mut M6502) -> u32 {
    let (mode, base, source) = match cpu.opcode {
        0x93 => (AddressMode::IndirectIndexed, 6, cpu.a & cpu.x),
        0x9C => (AddressMode::AbsoluteX, 5, cpu.y),
        0x9E => (AddressMode::AbsoluteY, 5, cpu.x),
        0x9B => {
            cpu.sp = cpu.a & cpu.x;
            (AddressMode::AbsoluteY, 5, cpu.sp)
        }
        _ => (AddressMode::AbsoluteY, 5, cpu.a & cpu.x),
    };
    let operand = cpu.operand(mode, true);
    let written = source & ((operand.address >> 8) as u8).wrapping_add(1);
    cpu.write_byte(operand.address, written);
    base
}

fn unstable(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let mut result = cpu.a & 0xEE;
    if cpu.opcode == 0x8B {
        result &= cpu.x;
    }
    cpu.a = result & value;
    if cpu.opcode == 0xAB {
        cpu.x = cpu.a;
    }
    set_nz(cpu, cpu.a);
    2
}

const LOADS: [u8; 18] = [
    0xA0, 0xA1, 0xA2, 0xA4, 0xA5, 0xA6, 0xA9, 0xAC, 0xAD, 0xAE, 0xB1, 0xB4, 0xB5, 0xB6, 0xB9, 0xBC,
    0xBD, 0xBE,
];
const STORES: [u8; 13] = [
    0x81, 0x84, 0x85, 0x86, 0x8C, 0x8D, 0x8E, 0x91, 0x94, 0x95, 0x96, 0x99, 0x9D,
];
const TRANSFERS: [u8; 6] = [0x8A, 0x98, 0x9A, 0xA8, 0xAA, 0xBA];
const ALU: [u8; 41] = [
    0x01, 0x05, 0x09, 0x0D, 0x11, 0x15, 0x19, 0x1D, 0x21, 0x25, 0x29, 0x2D, 0x31, 0x35, 0x39, 0x3D,
    0x41, 0x45, 0x49, 0x4D, 0x51, 0x55, 0x59, 0x5D, 0x61, 0x65, 0x69, 0x6D, 0x71, 0x75, 0x79, 0x7D,
    0xE1, 0xE5, 0xE9, 0xEB, 0xED, 0xF1, 0xF5, 0xF9, 0xFD,
];
const COMPARES: [u8; 14] = [
    0xC0, 0xC1, 0xC4, 0xC5, 0xC9, 0xCC, 0xCD, 0xD1, 0xD5, 0xD9, 0xDD, 0xE0, 0xE4, 0xEC,
];
const BITS: [u8; 2] = [0x24, 0x2C];
const INC_DECS: [u8; 12] = [
    0x88, 0xC6, 0xC8, 0xCA, 0xCE, 0xD6, 0xDE, 0xE6, 0xE8, 0xEE, 0xF6, 0xFE,
];
const SHIFTS: [u8; 20] = [
    0x06, 0x0A, 0x0E, 0x16, 0x1E, 0x26, 0x2A, 0x2E, 0x36, 0x3E, 0x46, 0x4A, 0x4E, 0x56, 0x5E, 0x66,
    0x6A, 0x6E, 0x76, 0x7E,
];
const JUMPS: [u8; 4] = [0x20, 0x4C, 0x60, 0x6C];
const BRANCHES: [u8; 8] = [0x10, 0x30, 0x50, 0x70, 0x90, 0xB0, 0xD0, 0xF0];
const FLAGS: [u8; 7] = [0x18, 0x38, 0x58, 0x78, 0xB8, 0xD8, 0xF8];
const STACKS: [u8; 4] = [0x08, 0x28, 0x48, 0x68];
const NOPS: [u8; 27] = [
    0x04, 0x0C, 0x14, 0x1A, 0x1C, 0x34, 0x3A, 0x3C, 0x44, 0x54, 0x5A, 0x5C, 0x64, 0x74, 0x7A, 0x7C,
    0x80, 0x82, 0x89, 0xC2, 0xD4, 0xDA, 0xDC, 0xE2, 0xF4, 0xFA, 0xFC,
];
const KILS: [u8; 12] = [
    0x02, 0x12, 0x22, 0x32, 0x42, 0x52, 0x62, 0x72, 0x92, 0xB2, 0xD2, 0xF2,
];
const LAXS: [u8; 6] = [0xA3, 0xA7, 0xAF, 0xB3, 0xB7, 0xBF];
const SAXS: [u8; 4] = [0x83, 0x87, 0x8F, 0x97];
const SLOS: [u8; 7] = [0x03, 0x07, 0x0F, 0x13, 0x17, 0x1B, 0x1F];
const RLAS: [u8; 7] = [0x23, 0x27, 0x2F, 0x33, 0x37, 0x3B, 0x3F];
const SRES: [u8; 7] = [0x43, 0x47, 0x4F, 0x53, 0x57, 0x5B, 0x5F];
const RRAS: [u8; 7] = [0x63, 0x67, 0x6F, 0x73, 0x77, 0x7B, 0x7F];
const DCPS: [u8; 7] = [0xC3, 0xC7, 0xCF, 0xD3, 0xD7, 0xDB, 0xDF];
const ISCS: [u8; 7] = [0xE3, 0xE7, 0xEF, 0xF3, 0xF7, 0xFB, 0xFF];
const ANCS: [u8; 2] = [0x0B, 0x2B];
const HIGHS: [u8; 5] = [0x93, 0x9B, 0x9C, 0x9E, 0x9F];
const UNSTABLES: [u8; 2] = [0x8B, 0xAB];

const fn bind(mut handlers: [Handler; 256], opcodes: &[u8], handler: Handler) -> [Handler; 256] {
    let mut index = 0;
    while index < opcodes.len() {
        handlers[opcodes[index] as usize] = handler;
        index += 1;
    }
    handlers
}

const fn table() -> [Handler; 256] {
    let handlers = [nop as Handler; 256];
    let handlers = bind(handlers, &LOADS, load);
    let handlers = bind(handlers, &STORES, store);
    let handlers = bind(handlers, &TRANSFERS, transfer);
    let handlers = bind(handlers, &ALU, alu);
    let handlers = bind(handlers, &COMPARES, compare);
    let handlers = bind(handlers, &BITS, bit);
    let handlers = bind(handlers, &INC_DECS, inc_dec);
    let handlers = bind(handlers, &SHIFTS, shift);
    let handlers = bind(handlers, &JUMPS, jump);
    let handlers = bind(handlers, &BRANCHES, branch);
    let handlers = bind(handlers, &[0x00], brk);
    let handlers = bind(handlers, &FLAGS, flag);
    let handlers = bind(handlers, &STACKS, stack);
    let handlers = bind(handlers, &[0x40], rti);
    let handlers = bind(handlers, &[0xEA], nop);
    let handlers = bind(handlers, &NOPS, unofficial_nop);
    let handlers = bind(handlers, &KILS, kil);
    let handlers = bind(handlers, &LAXS, lax);
    let handlers = bind(handlers, &SAXS, sax);
    let handlers = bind(handlers, &SLOS, rmw_alu);
    let handlers = bind(handlers, &RLAS, rmw_alu);
    let handlers = bind(handlers, &SRES, rmw_alu);
    let handlers = bind(handlers, &RRAS, rmw_alu);
    let handlers = bind(handlers, &DCPS, rmw_alu);
    let handlers = bind(handlers, &ISCS, rmw_alu);
    let handlers = bind(handlers, &ANCS, anc);
    let handlers = bind(handlers, &[0x4B], alr);
    let handlers = bind(handlers, &[0x6B], arr);
    let handlers = bind(handlers, &[0xCB], axs);
    let handlers = bind(handlers, &[0xBB], las);
    let handlers = bind(handlers, &HIGHS, high_store);
    bind(handlers, &UNSTABLES, unstable)
}

static TABLE: [Handler; 256] = table();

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
            opcode: 0,
            irq: false,
            nmi: false,
            nmi_pending: false,
            halted: false,
            address_mask,
        }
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
        TABLE[usize::from(opcode)](self)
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
        memory.data[1] = 0x1A;
        let reads = Rc::clone(&memory.reads);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x1000, 0x1400, memory)
            .unwrap();
        let mut cpu = M6502::new();
        cpu.pc = 0x1000;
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

    #[test]
    fn every_official_opcode_is_bound_to_a_handler() {
        use super::{
            ALU, ANCS, BITS, BRANCHES, COMPARES, DCPS, FLAGS, HIGHS, INC_DECS, ISCS, JUMPS, KILS,
            LAXS, LOADS, NOPS, RLAS, RRAS, SAXS, SHIFTS, SLOS, SRES, STACKS, STORES, TABLE,
            TRANSFERS, UNSTABLES, alr, alu, anc, arr, axs, bit, branch, brk, compare, flag,
            high_store, inc_dec, jump, kil, las, lax, load, nop, rmw_alu, rti, sax, shift, stack,
            store, transfer, unofficial_nop, unstable,
        };
        use std::ptr::fn_addr_eq;

        const OFFICIAL: [u8; 151] = [
            0x00, 0x01, 0x05, 0x06, 0x08, 0x09, 0x0A, 0x0D, 0x0E, 0x10, 0x11, 0x15, 0x16, 0x18,
            0x19, 0x1D, 0x1E, 0x20, 0x21, 0x24, 0x25, 0x26, 0x28, 0x29, 0x2A, 0x2C, 0x2D, 0x2E,
            0x30, 0x31, 0x35, 0x36, 0x38, 0x39, 0x3D, 0x3E, 0x40, 0x41, 0x45, 0x46, 0x48, 0x49,
            0x4A, 0x4C, 0x4D, 0x4E, 0x50, 0x51, 0x55, 0x56, 0x58, 0x59, 0x5D, 0x5E, 0x60, 0x61,
            0x65, 0x66, 0x68, 0x69, 0x6A, 0x6C, 0x6D, 0x6E, 0x70, 0x71, 0x75, 0x76, 0x78, 0x79,
            0x7D, 0x7E, 0x81, 0x84, 0x85, 0x86, 0x88, 0x8A, 0x8C, 0x8D, 0x8E, 0x90, 0x91, 0x94,
            0x95, 0x96, 0x98, 0x99, 0x9A, 0x9D, 0xA0, 0xA1, 0xA2, 0xA4, 0xA5, 0xA6, 0xA8, 0xA9,
            0xAA, 0xAC, 0xAD, 0xAE, 0xB0, 0xB1, 0xB4, 0xB5, 0xB6, 0xB8, 0xB9, 0xBA, 0xBC, 0xBD,
            0xBE, 0xC0, 0xC1, 0xC4, 0xC5, 0xC6, 0xC8, 0xC9, 0xCA, 0xCC, 0xCD, 0xCE, 0xD0, 0xD1,
            0xD5, 0xD6, 0xD8, 0xD9, 0xDD, 0xDE, 0xE0, 0xE1, 0xE4, 0xE5, 0xE6, 0xE8, 0xE9, 0xEA,
            0xEC, 0xED, 0xEE, 0xF0, 0xF1, 0xF5, 0xF6, 0xF8, 0xF9, 0xFD, 0xFE,
        ];

        let mut claimed = [false; 256];
        let mut official = Vec::new();
        {
            let mut claim = |opcodes: &[u8], handler: super::Handler| {
                for opcode in opcodes {
                    assert!(!claimed[usize::from(*opcode)], "duplicate {opcode:#04x}");
                    claimed[usize::from(*opcode)] = true;
                    official.push(*opcode);
                    assert!(
                        fn_addr_eq(TABLE[usize::from(*opcode)], handler),
                        "{opcode:#04x}"
                    );
                }
            };
            claim(&LOADS, load);
            claim(&STORES, store);
            claim(&TRANSFERS, transfer);
            let official_alu: Vec<u8> = ALU
                .iter()
                .copied()
                .filter(|opcode| *opcode != 0xEB)
                .collect();
            claim(&official_alu, alu);
            claim(&COMPARES, compare);
            claim(&BITS, bit);
            claim(&INC_DECS, inc_dec);
            claim(&SHIFTS, shift);
            claim(&JUMPS, jump);
            claim(&BRANCHES, branch);
            claim(&[0x00], brk);
            claim(&FLAGS, flag);
            claim(&STACKS, stack);
            claim(&[0x40], rti);
            claim(&[0xEA], nop);
        }
        official.sort_unstable();
        assert_eq!(official, OFFICIAL);

        let mut claim = |opcodes: &[u8], handler: super::Handler| {
            for opcode in opcodes {
                assert!(!claimed[usize::from(*opcode)], "duplicate {opcode:#04x}");
                claimed[usize::from(*opcode)] = true;
                assert!(
                    fn_addr_eq(TABLE[usize::from(*opcode)], handler),
                    "{opcode:#04x}"
                );
            }
        };
        claim(&[0xEB], alu);
        claim(&NOPS, unofficial_nop);
        claim(&KILS, kil);
        claim(&LAXS, lax);
        claim(&SAXS, sax);
        claim(&SLOS, rmw_alu);
        claim(&RLAS, rmw_alu);
        claim(&SRES, rmw_alu);
        claim(&RRAS, rmw_alu);
        claim(&DCPS, rmw_alu);
        claim(&ISCS, rmw_alu);
        claim(&ANCS, anc);
        claim(&[0x4B], alr);
        claim(&[0x6B], arr);
        claim(&[0xCB], axs);
        claim(&[0xBB], las);
        claim(&HIGHS, high_store);
        claim(&UNSTABLES, unstable);

        for opcode in 0u16..=255 {
            assert!(claimed[usize::from(opcode)], "{opcode:#04x}");
        }

        let mut cpu = ready(0x0200, 0, 0);
        plant(&mut cpu, 0x0200, &[0xEA, 0x1A]);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x0201);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x0202);
    }

    fn run(
        bytes: &[u8],
        x: u8,
        y: u8,
        a: u8,
        sp: u8,
        p: u8,
        patches: &[(u16, u8)],
    ) -> (M6502, u32) {
        let mut cpu = ready(0x1000, x, y);
        cpu.a = a;
        cpu.sp = sp;
        cpu.p = p;
        plant(&mut cpu, 0x1000, bytes);
        for (address, byte) in patches {
            cpu.write_byte(*address, *byte);
        }
        let cycles = cpu.step();
        (cpu, cycles)
    }

    fn flags_of(value: u8) -> u16 {
        let mut flags = 0x41u8;
        if value == 0 {
            flags |= 0x02;
        }
        if value & 0x80 != 0 {
            flags |= 0x80;
        }
        u16::from(flags | 0x20)
    }

    #[test]
    fn loads_set_n_and_z_and_keep_carry_and_overflow() {
        let mut seen = Vec::new();
        let mut check = |opcode,
                         operand: &[u8],
                         x,
                         y,
                         patches: &[(u16, u8)],
                         loaded,
                         cycles,
                         register: &str| {
            seen.push(opcode);
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(operand);
            let (cpu, got) = run(&bytes, x, y, 0x11, 0x22, 0x41, patches);
            assert_eq!(got, cycles, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, register), u16::from(loaded), "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), flags_of(loaded), "{opcode:#04x}");
            if register != "A" {
                assert_eq!(value(&cpu, "A"), 0x11, "{opcode:#04x}");
            }
            if register != "X" {
                assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            }
            if register != "Y" {
                assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            }
        };

        check(0xA9, &[0x80], 0, 0, &[], 0x80, 2, "A");
        check(0xA9, &[0x00], 0, 0, &[], 0x00, 2, "A");
        check(0xA9, &[0x01], 0, 0, &[], 0x01, 2, "A");
        check(0xA2, &[0x80], 0, 0, &[], 0x80, 2, "X");
        check(0xA2, &[0x00], 0, 0, &[], 0x00, 2, "X");
        check(0xA0, &[0x80], 0, 0, &[], 0x80, 2, "Y");
        check(0xA0, &[0x00], 0, 0, &[], 0x00, 2, "Y");
        check(0xA5, &[0x40], 0, 0, &[(0x0040, 0x80)], 0x80, 3, "A");
        check(0xA6, &[0x41], 0, 0, &[(0x0041, 0x80)], 0x80, 3, "X");
        check(0xA4, &[0x42], 0, 0, &[(0x0042, 0x80)], 0x80, 3, "Y");
        check(0xB5, &[0x40], 0x02, 0, &[(0x0042, 0x80)], 0x80, 4, "A");
        check(0xB4, &[0x40], 0x01, 0, &[(0x0041, 0x80)], 0x80, 4, "Y");
        check(0xB6, &[0x40], 0, 0x03, &[(0x0043, 0x80)], 0x80, 4, "X");
        check(0xAD, &[0x34, 0x12], 0, 0, &[(0x1234, 0x80)], 0x80, 4, "A");
        check(0xAE, &[0x34, 0x12], 0, 0, &[(0x1234, 0x80)], 0x80, 4, "X");
        check(0xAC, &[0x34, 0x12], 0, 0, &[(0x1234, 0x80)], 0x80, 4, "Y");
        check(
            0xBD,
            &[0x00, 0x21],
            0x01,
            0,
            &[(0x2101, 0x80)],
            0x80,
            4,
            "A",
        );
        check(
            0xBD,
            &[0xFF, 0x20],
            0x01,
            0,
            &[(0x2100, 0x80)],
            0x80,
            5,
            "A",
        );
        check(
            0xBC,
            &[0x00, 0x21],
            0x01,
            0,
            &[(0x2101, 0x80)],
            0x80,
            4,
            "Y",
        );
        check(
            0xBC,
            &[0xFF, 0x20],
            0x01,
            0,
            &[(0x2100, 0x80)],
            0x80,
            5,
            "Y",
        );
        check(
            0xB9,
            &[0x00, 0x21],
            0,
            0x01,
            &[(0x2101, 0x80)],
            0x80,
            4,
            "A",
        );
        check(
            0xB9,
            &[0xFF, 0x20],
            0,
            0x01,
            &[(0x2100, 0x80)],
            0x80,
            5,
            "A",
        );
        check(
            0xBE,
            &[0x00, 0x21],
            0,
            0x01,
            &[(0x2101, 0x80)],
            0x80,
            4,
            "X",
        );
        check(
            0xBE,
            &[0xFF, 0x20],
            0,
            0x01,
            &[(0x2100, 0x80)],
            0x80,
            5,
            "X",
        );
        check(
            0xA1,
            &[0x10],
            0x01,
            0,
            &[(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x80)],
            0x80,
            6,
            "A",
        );
        check(
            0xB1,
            &[0x20],
            0,
            0x01,
            &[(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x80)],
            0x80,
            5,
            "A",
        );
        check(
            0xB1,
            &[0x20],
            0,
            0x01,
            &[(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x80)],
            0x80,
            6,
            "A",
        );

        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::LOADS);
    }

    #[test]
    fn stores_write_the_register_and_leave_flags() {
        let mut seen = Vec::new();
        let mut check =
            |opcode, operand: &[u8], x, y, a, patches: &[(u16, u8)], address: u16, cycles| {
                seen.push(opcode);
                let mut bytes = vec![opcode];
                bytes.extend_from_slice(operand);
                let (mut cpu, got) = run(&bytes, x, y, a, 0x22, 0x41, patches);
                assert_eq!(got, cycles, "{opcode:#04x}");
                assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
                assert_eq!(cpu.read_byte(address), 0x3C, "{opcode:#04x}");
                assert_eq!(value(&cpu, "P"), 0x61, "{opcode:#04x}");
                assert_eq!(value(&cpu, "A"), u16::from(a), "{opcode:#04x}");
                assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
                assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            };

        check(0x85, &[0x50], 0x11, 0x22, 0x3C, &[], 0x0050, 3);
        check(0x86, &[0x51], 0x3C, 0x22, 0x11, &[], 0x0051, 3);
        check(0x84, &[0x52], 0x11, 0x3C, 0x11, &[], 0x0052, 3);
        check(0x95, &[0x50], 0x02, 0x22, 0x3C, &[], 0x0052, 4);
        check(0x94, &[0x50], 0x01, 0x3C, 0x11, &[], 0x0051, 4);
        check(0x96, &[0x50], 0x3C, 0x03, 0x11, &[], 0x0053, 4);
        check(0x8D, &[0x34, 0x12], 0x11, 0x22, 0x3C, &[], 0x1234, 4);
        check(0x8E, &[0x34, 0x12], 0x3C, 0x22, 0x11, &[], 0x1234, 4);
        check(0x8C, &[0x34, 0x12], 0x11, 0x3C, 0x11, &[], 0x1234, 4);
        check(0x9D, &[0x00, 0x21], 0x01, 0x22, 0x3C, &[], 0x2101, 5);
        check(0x9D, &[0xFF, 0x20], 0x01, 0x22, 0x3C, &[], 0x2100, 5);
        check(0x99, &[0xFF, 0x20], 0x11, 0x01, 0x3C, &[], 0x2100, 5);
        check(
            0x81,
            &[0x10],
            0x01,
            0x22,
            0x3C,
            &[(0x0011, 0x34), (0x0012, 0x12)],
            0x1234,
            6,
        );
        check(
            0x91,
            &[0x20],
            0x11,
            0x01,
            0x3C,
            &[(0x0020, 0x00), (0x0021, 0x21)],
            0x2101,
            6,
        );
        check(
            0x91,
            &[0x20],
            0x11,
            0x01,
            0x3C,
            &[(0x0020, 0xFF), (0x0021, 0x20)],
            0x2100,
            6,
        );

        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::STORES);
    }

    #[test]
    fn transfers_copy_the_register_and_txs_leaves_flags() {
        let (cpu, cycles) = run(&[0xAA], 0x01, 0x02, 0x80, 0xFE, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(cpu.pc, 0x1001);
        assert_eq!(value(&cpu, "X"), 0x80);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "P"), flags_of(0x80));

        let (cpu, cycles) = run(&[0xA8], 0x01, 0x02, 0x80, 0xFE, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "Y"), 0x80);
        assert_eq!(value(&cpu, "P"), flags_of(0x80));

        let (cpu, cycles) = run(&[0x8A], 0x00, 0x02, 0x11, 0xFE, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "X"), 0x00);
        assert_eq!(value(&cpu, "P"), flags_of(0x00));

        let (cpu, cycles) = run(&[0x98], 0x01, 0x80, 0x11, 0xFE, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "Y"), 0x80);
        assert_eq!(value(&cpu, "P"), flags_of(0x80));

        let (cpu, cycles) = run(&[0xBA], 0x01, 0x02, 0x11, 0x00, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "X"), 0x00);
        assert_eq!(value(&cpu, "SP"), 0x00);
        assert_eq!(value(&cpu, "P"), flags_of(0x00));

        let (cpu, cycles) = run(&[0xBA], 0x01, 0x02, 0x11, 0x80, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "X"), 0x80);
        assert_eq!(value(&cpu, "P"), flags_of(0x80));

        let (cpu, cycles) = run(&[0x9A], 0x00, 0x02, 0x11, 0xFE, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "SP"), 0x00);
        assert_eq!(value(&cpu, "X"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x61);
        assert_eq!(value(&cpu, "A"), 0x11);
    }

    #[test]
    fn binary_alu_sets_n_z_and_adc_sbc_also_set_carry_and_overflow() {
        let (cpu, cycles) = run(&[0x29, 0x0F], 0, 0, 0xFF, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "P"), 0x61);

        let (cpu, cycles) = run(&[0x09, 0x0F], 0, 0, 0xF0, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "P"), 0xE1);

        let (cpu, cycles) = run(&[0x49, 0xFF], 0, 0, 0x0F, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "P"), 0xE1);

        let (cpu, cycles) = run(&[0x69, 0x01], 0, 0, 0xFF, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x23);

        let (cpu, cycles) = run(&[0x69, 0x50], 0, 0, 0x50, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xA0);
        assert_eq!(value(&cpu, "P"), 0xE0);

        let (cpu, cycles) = run(&[0xE9, 0x01], 0, 0, 0x00, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xFE);
        assert_eq!(value(&cpu, "P"), 0xA0);

        let (cpu, cycles) = run(&[0xE9, 0x01], 0, 0, 0x80, 0x55, 0x01, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x7F);
        assert_eq!(value(&cpu, "P"), 0x61);
        assert_eq!(value(&cpu, "X"), 0);
        assert_eq!(value(&cpu, "SP"), 0x55);

        let (cpu, cycles) = run(&[0x69, 0x01], 0, 0, 0x09, 0x55, 0x08, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "P"), 0x28);
    }

    #[test]
    fn decimal_adc_and_sbc_keep_nmos_results_for_valid_and_invalid_bcd() {
        // opcode, A, operand, P in, A out, P out. P includes the decimal flag.
        let cases = [
            (0x69, 0x09, 0x01, 0x08, 0x10, 0x28),
            (0x69, 0x99, 0x01, 0x08, 0x00, 0xA9),
            (0x69, 0x50, 0x50, 0x08, 0x00, 0xE9),
            (0x69, 0x00, 0x00, 0x08, 0x00, 0x2A),
            (0x69, 0x58, 0x46, 0x09, 0x05, 0xE9),
            (0x69, 0x89, 0x76, 0x08, 0x65, 0x29),
            (0x69, 0x89, 0x76, 0x09, 0x66, 0x2B),
            (0x69, 0x93, 0x82, 0x08, 0x75, 0x69),
            (0x69, 0x0A, 0x00, 0x08, 0x10, 0x28),
            (0x69, 0x0F, 0x01, 0x08, 0x16, 0x28),
            (0x69, 0x80, 0xF0, 0x08, 0xD0, 0x69),
            (0x69, 0x80, 0xFA, 0x08, 0xE0, 0xA9),
            (0x69, 0xF0, 0x10, 0x08, 0x60, 0x2B),
            (0xE9, 0x00, 0x01, 0x09, 0x99, 0xA8),
            (0xE9, 0x46, 0x12, 0x09, 0x34, 0x29),
            (0xE9, 0x90, 0x0F, 0x09, 0x8B, 0xA9),
        ];
        for (opcode, a, operand, flags, expect_a, expect_p) in cases {
            let (cpu, cycles) = run(&[opcode, operand], 0, 0, a, 0x55, flags, &[]);
            assert_eq!(cycles, 2, "opcode {opcode:#04X}");
            assert_eq!(
                value(&cpu, "A"),
                expect_a,
                "opcode {opcode:#04X} a {a:#04X}"
            );
            assert_eq!(
                value(&cpu, "P"),
                expect_p,
                "opcode {opcode:#04X} a {a:#04X}"
            );
            assert_eq!(value(&cpu, "X"), 0);
            assert_eq!(value(&cpu, "SP"), 0x55);
        }
    }

    #[test]
    fn every_alu_opcode_uses_its_operand_and_cycle_count() {
        let mut seen = Vec::new();
        let mut check = |opcode: u8, crossed: bool| {
            seen.push(opcode);
            let kind = if opcode == 0xEB { 0x09 } else { opcode & 0x1F };
            let (operand, x, y, patches) = match (kind, crossed) {
                (0x09, _) => (vec![0x22], 0, 0, vec![]),
                (0x05, _) => (vec![0x40], 0, 0, vec![(0x0040, 0x22)]),
                (0x15, _) => (vec![0x40], 2, 0, vec![(0x0042, 0x22)]),
                (0x0D, _) => (vec![0x34, 0x12], 0, 0, vec![(0x1234, 0x22)]),
                (0x1D, false) => (vec![0x00, 0x21], 1, 0, vec![(0x2101, 0x22)]),
                (0x1D, true) => (vec![0xFF, 0x20], 1, 0, vec![(0x2100, 0x22)]),
                (0x19, false) => (vec![0x00, 0x21], 0, 1, vec![(0x2101, 0x22)]),
                (0x19, true) => (vec![0xFF, 0x20], 0, 1, vec![(0x2100, 0x22)]),
                (0x01, _) => (
                    vec![0x10],
                    1,
                    0,
                    vec![(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x22)],
                ),
                (0x11, false) => (
                    vec![0x20],
                    0,
                    1,
                    vec![(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x22)],
                ),
                (0x11, true) => (
                    vec![0x20],
                    0,
                    1,
                    vec![(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x22)],
                ),
                _ => panic!("{opcode:#04x}"),
            };
            let base = match kind {
                0x09 => 2,
                0x05 => 3,
                0x15 | 0x0D | 0x1D | 0x19 => 4,
                0x01 => 6,
                0x11 => 5,
                _ => panic!("{opcode:#04x}"),
            };
            let cycles = base + u32::from(crossed);
            let (expect_a, expect_p) = match opcode & 0xE0 {
                0x20 => (0x20, 0x61),
                0x00 => (0xF2, 0xE1),
                0x40 => (0xD2, 0xE1),
                0x60 => (0x13, 0x21),
                0xE0 => (0xCE, 0xA1),
                _ => panic!("{opcode:#04x}"),
            };
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(&operand);
            let (cpu, got) = run(&bytes, x, y, 0xF0, 0x55, 0x41, &patches);
            assert_eq!(got, cycles, "{opcode:#04x} crossed={crossed}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), expect_a, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
        };

        for opcode in super::ALU {
            check(opcode, false);
            if matches!(opcode & 0x1F, 0x11 | 0x19 | 0x1D) {
                check(opcode, true);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::ALU);
    }

    #[test]
    fn compare_sets_n_z_c_without_writing_the_register() {
        let (cpu, cycles) = run(&[0xC9, 0xF0], 0x11, 0x22, 0xF0, 0x55, 0x40, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "P"), 0x63);
        assert_eq!(value(&cpu, "X"), 0x11);
        assert_eq!(value(&cpu, "Y"), 0x22);

        let (cpu, cycles) = run(&[0xC9, 0xF1], 0x11, 0x22, 0xF0, 0x55, 0x40, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "P"), 0xE0);

        let mut seen = Vec::new();
        let mut check = |opcode: u8, crossed: bool| {
            seen.push(opcode);
            let kind = match opcode {
                0xE0 | 0xC0 => 0x09,
                0xE4 | 0xC4 => 0x05,
                0xEC | 0xCC => 0x0D,
                _ => opcode & 0x1F,
            };
            let (operand, mut x, mut y, patches) = match (kind, crossed) {
                (0x09, _) => (vec![0x22], 0, 0, vec![]),
                (0x05, _) => (vec![0x40], 0, 0, vec![(0x0040, 0x22)]),
                (0x15, _) => (vec![0x40], 2, 0, vec![(0x0042, 0x22)]),
                (0x0D, _) => (vec![0x34, 0x12], 0, 0, vec![(0x1234, 0x22)]),
                (0x1D, false) => (vec![0x00, 0x21], 1, 0, vec![(0x2101, 0x22)]),
                (0x1D, true) => (vec![0xFF, 0x20], 1, 0, vec![(0x2100, 0x22)]),
                (0x19, false) => (vec![0x00, 0x21], 0, 1, vec![(0x2101, 0x22)]),
                (0x19, true) => (vec![0xFF, 0x20], 0, 1, vec![(0x2100, 0x22)]),
                (0x01, _) => (
                    vec![0x10],
                    1,
                    0,
                    vec![(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x22)],
                ),
                (0x11, false) => (
                    vec![0x20],
                    0,
                    1,
                    vec![(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x22)],
                ),
                (0x11, true) => (
                    vec![0x20],
                    0,
                    1,
                    vec![(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x22)],
                ),
                _ => panic!("{opcode:#04x}"),
            };
            let base = match kind {
                0x09 => 2,
                0x05 => 3,
                0x15 | 0x0D | 0x1D | 0x19 => 4,
                0x01 => 6,
                0x11 => 5,
                _ => panic!("{opcode:#04x}"),
            };
            let (a, expect_p) = match opcode {
                0xE0 | 0xE4 | 0xEC => {
                    x = 0x80;
                    (0x11, 0x61)
                }
                0xC0 | 0xC4 | 0xCC => {
                    y = 0x01;
                    (0x11, 0xE0)
                }
                _ => (0xF0, 0xE1),
            };
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(&operand);
            let (cpu, got) = run(&bytes, x, y, a, 0x55, 0x40, &patches);
            assert_eq!(got, base + u32::from(crossed), "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), u16::from(a), "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
        };

        for opcode in super::COMPARES {
            check(opcode, false);
            if matches!(opcode, 0xD1 | 0xD9 | 0xDD) {
                check(opcode, true);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::COMPARES);
    }

    #[test]
    fn bit_sets_n_and_v_from_the_operand_and_z_from_the_and() {
        let check = |opcode, operand: &[u8], a, patches: &[(u16, u8)], expect_p, cycles| {
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(operand);
            let (cpu, got) = run(&bytes, 0x11, 0x22, a, 0x55, 0x01, patches);
            assert_eq!(got, cycles, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), u16::from(a), "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), 0x11, "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), 0x22, "{opcode:#04x}");
        };

        check(0x24, &[0x40], 0x0F, &[(0x0040, 0xC0)], 0xE3, 3);
        check(0x2C, &[0x34, 0x12], 0x0F, &[(0x1234, 0xC0)], 0xE3, 4);
        check(0x24, &[0x40], 0x40, &[(0x0040, 0x40)], 0x61, 3);
        check(0x24, &[0x40], 0x0F, &[(0x0040, 0x00)], 0x23, 3);
    }

    #[test]
    fn inc_and_dec_write_the_result_and_set_n_z() {
        let (cpu, cycles) = run(&[0xE8], 0xFF, 0x11, 0x22, 0x55, 0x01, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "X"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x23);
        assert_eq!(value(&cpu, "Y"), 0x11);
        assert_eq!(value(&cpu, "A"), 0x22);

        let (cpu, cycles) = run(&[0xCA], 0x00, 0x11, 0x22, 0x55, 0x01, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "X"), 0xFF);
        assert_eq!(value(&cpu, "P"), 0xA1);

        let (cpu, cycles) = run(&[0xC8], 0x11, 0x7F, 0x22, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "Y"), 0x80);
        assert_eq!(value(&cpu, "P"), 0xE1);

        let (cpu, cycles) = run(&[0x88], 0x11, 0x01, 0x22, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "Y"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x63);

        let mut seen = Vec::new();
        let mut check = |opcode: u8, crossed: bool| {
            seen.push(opcode);
            let increment = matches!(opcode, 0xC8 | 0xE6 | 0xE8 | 0xEE | 0xF6 | 0xFE);
            let expect = if increment { 0x80 } else { 0x7E };
            let expect_p = if increment { 0xE1 } else { 0x61 };
            let (operand, x, y, patches, address, cycles) = match opcode {
                0xE8 | 0xCA => (vec![], 0x7F, 0x11, vec![], None, 2),
                0xC8 | 0x88 => (vec![], 0x11, 0x7F, vec![], None, 2),
                0xE6 | 0xC6 => (
                    vec![0x40],
                    0x11,
                    0x12,
                    vec![(0x0040u16, 0x7Fu8)],
                    Some(0x0040),
                    5,
                ),
                0xF6 | 0xD6 => (
                    vec![0x40],
                    0x02,
                    0x12,
                    vec![(0x0042, 0x7F)],
                    Some(0x0042),
                    6,
                ),
                0xEE | 0xCE => (
                    vec![0x34, 0x12],
                    0x11,
                    0x12,
                    vec![(0x1234, 0x7F)],
                    Some(0x1234),
                    6,
                ),
                0xFE | 0xDE if !crossed => (
                    vec![0x00, 0x21],
                    0x01,
                    0x12,
                    vec![(0x2101, 0x7F)],
                    Some(0x2101),
                    7,
                ),
                0xFE | 0xDE => (
                    vec![0xFF, 0x20],
                    0x01,
                    0x12,
                    vec![(0x2100, 0x7F)],
                    Some(0x2100),
                    7,
                ),
                _ => panic!("{opcode:#04x}"),
            };
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(&operand);
            let (mut cpu, got) = run(&bytes, x, y, 0x22, 0x55, 0x41, &patches);
            assert_eq!(got, cycles, "{opcode:#04x} crossed={crossed}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x22, "{opcode:#04x}");
            if let Some(address) = address {
                assert_eq!(cpu.read_byte(address), expect, "{opcode:#04x}");
                assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
                assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            } else if matches!(opcode, 0xE8 | 0xCA) {
                assert_eq!(value(&cpu, "X"), u16::from(expect), "{opcode:#04x}");
                assert_eq!(value(&cpu, "Y"), 0x11, "{opcode:#04x}");
            } else {
                assert_eq!(value(&cpu, "Y"), u16::from(expect), "{opcode:#04x}");
                assert_eq!(value(&cpu, "X"), 0x11, "{opcode:#04x}");
            }
        };

        for opcode in super::INC_DECS {
            check(opcode, false);
            if matches!(opcode, 0xDE | 0xFE) {
                check(opcode, true);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::INC_DECS);
    }

    #[test]
    fn shifts_write_the_result_and_rotate_through_carry() {
        let (cpu, cycles) = run(&[0x0A], 0, 0, 0x80, 0x55, 0x40, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x63);

        let (cpu, cycles) = run(&[0x4A], 0, 0, 0x01, 0x55, 0x40, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x63);

        let (cpu, cycles) = run(&[0x2A], 0, 0, 0x80, 0x55, 0x41, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x01);
        assert_eq!(value(&cpu, "P"), 0x61);

        let (cpu, cycles) = run(&[0x2A], 0, 0, 0x00, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x22);

        let (cpu, cycles) = run(&[0x6A], 0, 0, 0x01, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x23);

        let (cpu, cycles) = run(&[0x6A], 0, 0, 0x00, 0x55, 0x01, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "P"), 0xA0);

        let mut seen = Vec::new();
        let mut check = |opcode: u8, crossed: bool| {
            seen.push(opcode);
            let kind = opcode & 0x1F;
            let (operand, x, y, patches, address, cycles) = match (kind, crossed) {
                (0x0A, _) => (vec![], 0x11, 0x12, vec![], None, 2),
                (0x06, _) => (
                    vec![0x40],
                    0x11,
                    0x12,
                    vec![(0x0040u16, 0x81u8)],
                    Some(0x0040),
                    5,
                ),
                (0x16, _) => (
                    vec![0x40],
                    0x02,
                    0x12,
                    vec![(0x0042, 0x81)],
                    Some(0x0042),
                    6,
                ),
                (0x0E, _) => (
                    vec![0x34, 0x12],
                    0x11,
                    0x12,
                    vec![(0x1234, 0x81)],
                    Some(0x1234),
                    6,
                ),
                (0x1E, false) => (
                    vec![0x00, 0x21],
                    0x01,
                    0x12,
                    vec![(0x2101, 0x81)],
                    Some(0x2101),
                    7,
                ),
                (0x1E, true) => (
                    vec![0xFF, 0x20],
                    0x01,
                    0x12,
                    vec![(0x2100, 0x81)],
                    Some(0x2100),
                    7,
                ),
                _ => panic!("{opcode:#04x}"),
            };
            let (expect, expect_p) = match opcode & 0xE0 {
                0x00 => (0x02, 0x61),
                0x20 => (0x03, 0x61),
                0x40 => (0x40, 0x61),
                0x60 => (0xC0, 0xE1),
                _ => panic!("{opcode:#04x}"),
            };
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(&operand);
            let a = if address.is_none() { 0x81 } else { 0x11 };
            let (mut cpu, got) = run(&bytes, x, y, a, 0x55, 0x41, &patches);
            assert_eq!(got, cycles, "{opcode:#04x} crossed={crossed}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            if let Some(address) = address {
                assert_eq!(cpu.read_byte(address), expect, "{opcode:#04x}");
                assert_eq!(value(&cpu, "A"), 0x11, "{opcode:#04x}");
            } else {
                assert_eq!(value(&cpu, "A"), u16::from(expect), "{opcode:#04x}");
            }
        };

        for opcode in super::SHIFTS {
            check(opcode, false);
            if opcode & 0x1F == 0x1E {
                check(opcode, true);
            }
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, super::SHIFTS);
    }

    #[test]
    fn jumps_set_pc_and_jsr_pushes_the_last_operand_byte() {
        let (cpu, cycles) = run(&[0x4C, 0x34, 0x12], 0x11, 0x22, 0x33, 0xFD, 0x41, &[]);
        assert_eq!(cycles, 3);
        assert_eq!(value(&cpu, "PC"), 0x1234);
        assert_eq!(value(&cpu, "SP"), 0xFD);
        assert_eq!(value(&cpu, "P"), 0x61);
        assert_eq!(value(&cpu, "A"), 0x33);
        assert_eq!(value(&cpu, "X"), 0x11);
        assert_eq!(value(&cpu, "Y"), 0x22);

        let (cpu, cycles) = run(
            &[0x6C, 0x00, 0x02],
            0x11,
            0x22,
            0x33,
            0xFD,
            0x41,
            &[(0x0200, 0x34), (0x0201, 0x12)],
        );
        assert_eq!(cycles, 5);
        assert_eq!(value(&cpu, "PC"), 0x1234);
        assert_eq!(value(&cpu, "SP"), 0xFD);
        assert_eq!(value(&cpu, "P"), 0x61);

        let (cpu, cycles) = run(
            &[0x6C, 0xFF, 0x02],
            0x11,
            0x22,
            0x33,
            0xFD,
            0x41,
            &[(0x02FF, 0x34), (0x0200, 0x12), (0x0300, 0x99)],
        );
        assert_eq!(cycles, 5);
        assert_eq!(value(&cpu, "PC"), 0x1234);

        let (mut cpu, cycles) = run(&[0x20, 0x00, 0x20], 0x11, 0x22, 0x33, 0xFF, 0x41, &[]);
        assert_eq!(cycles, 6);
        assert_eq!(value(&cpu, "PC"), 0x2000);
        assert_eq!(value(&cpu, "SP"), 0xFD);
        assert_eq!(value(&cpu, "P"), 0x61);
        assert_eq!(value(&cpu, "A"), 0x33);
        assert_eq!(cpu.read_byte(0x01FF), 0x10);
        assert_eq!(cpu.read_byte(0x01FE), 0x02);
        plant(&mut cpu, 0x2000, &[0x60]);
        assert_eq!(cpu.step(), 6);
        assert_eq!(value(&cpu, "PC"), 0x1003);
        assert_eq!(value(&cpu, "SP"), 0xFF);
        assert_eq!(value(&cpu, "P"), 0x61);

        let (mut cpu, cycles) = run(&[0x20, 0x00, 0x20], 0x11, 0x22, 0x33, 0x00, 0x41, &[]);
        assert_eq!(cycles, 6);
        assert_eq!(value(&cpu, "PC"), 0x2000);
        assert_eq!(value(&cpu, "SP"), 0xFE);
        assert_eq!(cpu.read_byte(0x0100), 0x10);
        assert_eq!(cpu.read_byte(0x01FF), 0x02);
        plant(&mut cpu, 0x2000, &[0x60]);
        assert_eq!(cpu.step(), 6);
        assert_eq!(value(&cpu, "PC"), 0x1003);
        assert_eq!(value(&cpu, "SP"), 0x00);
    }

    #[test]
    fn branches_take_two_three_or_four_cycles() {
        // opcode, flags that take the branch, flags that skip it
        let conditions = [
            (0x10, 0x00, 0x80),
            (0x30, 0x80, 0x00),
            (0x50, 0x00, 0x40),
            (0x70, 0x40, 0x00),
            (0x90, 0x00, 0x01),
            (0xB0, 0x01, 0x00),
            (0xD0, 0x00, 0x02),
            (0xF0, 0x02, 0x00),
        ];
        let mut seen = Vec::new();
        for (opcode, taken, skipped) in conditions {
            seen.push(opcode);
            let check = |pc, offset, flags, expect_pc, cycles| {
                let mut cpu = ready(pc, 0x11, 0x22);
                cpu.a = 0x33;
                cpu.sp = 0x55;
                cpu.p = flags;
                plant(&mut cpu, pc, &[opcode, offset]);
                assert_eq!(cpu.step(), cycles, "{opcode:#04x} at {pc:#06x}");
                assert_eq!(cpu.pc, expect_pc, "{opcode:#04x} at {pc:#06x}");
                assert_eq!(value(&cpu, "P"), u16::from(flags | 0x20), "{opcode:#04x}");
                assert_eq!(value(&cpu, "A"), 0x33, "{opcode:#04x}");
                assert_eq!(value(&cpu, "X"), 0x11, "{opcode:#04x}");
                assert_eq!(value(&cpu, "Y"), 0x22, "{opcode:#04x}");
                assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            };
            check(0x1000, 0x02, skipped, 0x1002, 2);
            check(0x1000, 0xFD, skipped, 0x1002, 2);
            check(0x1000, 0x02, taken, 0x1004, 3);
            check(0x1000, 0xFD, taken, 0x0FFF, 4);
            check(0x10FD, 0x02, taken, 0x1101, 4);
        }
        seen.sort_unstable();
        assert_eq!(seen, super::BRANCHES);
    }

    #[test]
    fn flag_ops_change_only_the_named_bit() {
        let cases = [
            (0x18, 0xE5, 0xE4),
            (0x38, 0xE4, 0xE5),
            (0x58, 0xE4, 0xE0),
            (0x78, 0xE0, 0xE4),
            (0xB8, 0xE4, 0xA4),
            (0xD8, 0xEC, 0xE4),
            (0xF8, 0xE4, 0xEC),
        ];
        let mut seen = Vec::new();
        for (opcode, flags, expect_p) in cases {
            seen.push(opcode);
            let (cpu, cycles) = run(&[opcode], 0x11, 0x22, 0x33, 0x55, flags, &[]);
            assert_eq!(cycles, 2, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1001, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x33, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), 0x11, "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), 0x22, "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
        }
        seen.sort_unstable();
        assert_eq!(seen, super::FLAGS);
    }

    #[test]
    fn brk_pushes_pc_and_p_with_the_break_bit_then_sets_i() {
        let mut cpu = ready(0x1000, 0x11, 0x22);
        cpu.a = 0x33;
        cpu.sp = 0xFF;
        cpu.p = 0xE0;
        plant(&mut cpu, 0x1000, &[0x00, 0xEA]);
        plant(&mut cpu, 0xFFFE, &[0x34, 0x12]);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x1234);
        assert_eq!(value(&cpu, "SP"), 0xFC);
        assert_eq!(value(&cpu, "P"), 0xE4);
        assert_eq!(cpu.read_byte(0x01FF), 0x10);
        assert_eq!(cpu.read_byte(0x01FE), 0x02);
        assert_eq!(cpu.read_byte(0x01FD), 0xF0);
        assert_eq!(value(&cpu, "A"), 0x33);
        assert_eq!(value(&cpu, "X"), 0x11);
        assert_eq!(value(&cpu, "Y"), 0x22);
    }

    #[test]
    fn irq_and_nmi_run_before_the_next_instruction() {
        let mut cpu = ready(0x1000, 0x11, 0x22);
        cpu.a = 0x33;
        cpu.sp = 0xFF;
        cpu.p = 0xE4;
        plant(&mut cpu, 0x1000, &[0xEA]);
        plant(&mut cpu, 0xFFFE, &[0x00, 0x20]);
        cpu.set_irq(true);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x1001);
        assert_eq!(value(&cpu, "SP"), 0xFF);

        cpu.pc = 0x1000;
        cpu.p = 0xE0;
        cpu.set_irq(true);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x2000);
        assert_eq!(value(&cpu, "SP"), 0xFC);
        assert_eq!(value(&cpu, "P"), 0xE4);
        assert_eq!(cpu.read_byte(0x01FF), 0x10);
        assert_eq!(cpu.read_byte(0x01FE), 0x00);
        assert_eq!(cpu.read_byte(0x01FD), 0xE0);
        plant(&mut cpu, 0x2000, &[0xEA]);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x2001);

        cpu.pc = 0x1000;
        cpu.sp = 0xFF;
        cpu.p = 0xE4;
        plant(&mut cpu, 0xFFFA, &[0x00, 0x30]);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x3000);
        assert_eq!(value(&cpu, "P"), 0xE4);
        assert_eq!(cpu.read_byte(0x01FD), 0xE4);
        plant(&mut cpu, 0x3000, &[0xEA]);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x3001);
        cpu.set_nmi(false);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x3000);
        assert_eq!(cpu.read_byte(0x01FC), 0x30);
        assert_eq!(cpu.read_byte(0x01FB), 0x01);

        cpu.pc = 0x1000;
        cpu.sp = 0xFF;
        cpu.p = 0xE0;
        cpu.set_irq(true);
        cpu.set_nmi(false);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x3000);

        cpu.pc = 0x1000;
        cpu.sp = 0xFF;
        cpu.p = 0xE4;
        cpu.set_nmi(false);
        plant(&mut cpu, 0x1000, &[0x58, 0xEA]);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x1001);
        assert_eq!(value(&cpu, "P"), 0xE0);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x2000);
        assert_eq!(cpu.read_byte(0x01FE), 0x01);

        cpu.pc = 0x1000;
        cpu.sp = 0xFF;
        cpu.p = 0xE0;
        cpu.set_irq(false);
        plant(&mut cpu, 0x1000, &[0x78, 0xEA]);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "P"), 0xE4);
        cpu.set_irq(true);
        assert_eq!(cpu.step(), 2);
        assert_eq!(cpu.pc, 0x1002);
    }

    #[test]
    fn rti_pulls_p_then_pc_without_adding_one() {
        let mut cpu = ready(0x1000, 0x11, 0x22);
        cpu.a = 0x33;
        cpu.sp = 0xFC;
        cpu.p = 0xE4;
        plant(&mut cpu, 0x1000, &[0x40]);
        plant(&mut cpu, 0x01FD, &[0x31, 0x34, 0x12]);
        assert_eq!(cpu.step(), 6);
        assert_eq!(cpu.pc, 0x1234);
        assert_eq!(value(&cpu, "SP"), 0xFF);
        assert_eq!(value(&cpu, "P"), 0x21);
        assert_eq!(value(&cpu, "A"), 0x33);
        assert_eq!(value(&cpu, "X"), 0x11);
        assert_eq!(value(&cpu, "Y"), 0x22);

        cpu.pc = 0x1000;
        cpu.sp = 0xFC;
        cpu.p = 0x24;
        plant(&mut cpu, 0x01FD, &[0x20, 0x00, 0x40]);
        plant(&mut cpu, 0x4000, &[0xEA]);
        plant(&mut cpu, 0xFFFE, &[0x00, 0x20]);
        cpu.set_irq(true);
        assert_eq!(cpu.step(), 6);
        assert_eq!(cpu.pc, 0x4000);
        assert_eq!(value(&cpu, "P"), 0x20);
        assert_eq!(cpu.step(), 7);
        assert_eq!(cpu.pc, 0x2000);
        assert_eq!(cpu.read_byte(0x01FE), 0x00);
        assert_eq!(cpu.read_byte(0x01FD), 0x20);
    }

    fn placed(kind: u8, crossed: bool, byte: u8) -> (Vec<u8>, u8, u8, Vec<(u16, u8)>, u16) {
        match (kind, crossed) {
            (0x07, _) => (vec![0x40], 0, 0, vec![(0x0040, byte)], 0x0040),
            (0x17, _) => (vec![0x40], 2, 0, vec![(0x0042, byte)], 0x0042),
            (0x0F, _) => (vec![0x34, 0x12], 0, 0, vec![(0x1234, byte)], 0x1234),
            (0x1F, false) => (vec![0x00, 0x21], 1, 0, vec![(0x2101, byte)], 0x2101),
            (0x1F, true) => (vec![0xFF, 0x20], 1, 0, vec![(0x2100, byte)], 0x2100),
            (0x1B, false) => (vec![0x00, 0x21], 0, 1, vec![(0x2101, byte)], 0x2101),
            (0x1B, true) => (vec![0xFF, 0x20], 0, 1, vec![(0x2100, byte)], 0x2100),
            (0x03, _) => (
                vec![0x10],
                1,
                0,
                vec![(0x0011, 0x34), (0x0012, 0x12), (0x1234, byte)],
                0x1234,
            ),
            (0x13, false) => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0x00), (0x0021, 0x21), (0x2101, byte)],
                0x2101,
            ),
            _ => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0xFF), (0x0021, 0x20), (0x2100, byte)],
                0x2100,
            ),
        }
    }

    fn rmw_cycles(kind: u8) -> u32 {
        match kind {
            0x07 => 5,
            0x17 | 0x0F => 6,
            0x1F | 0x1B => 7,
            _ => 8,
        }
    }

    fn check_rmw(opcodes: &[u8], mem: u8, expect_mem: u8, expect_a: u8, expect_p: u16) {
        let mut seen = Vec::new();
        for opcode in opcodes {
            seen.push(*opcode);
            for crossed in [false, true] {
                let kind = opcode & 0x1F;
                if crossed && !matches!(kind, 0x13 | 0x1B | 0x1F) {
                    continue;
                }
                let (operand, x, y, patches, address) = placed(kind, crossed, mem);
                let mut bytes = vec![*opcode];
                bytes.extend(operand);
                let (mut cpu, cycles) = run(&bytes, x, y, 0x0F, 0x55, 0x40, &patches);
                assert_eq!(cycles, rmw_cycles(kind), "{opcode:#04x}");
                assert_eq!(cpu.read_byte(address), expect_mem, "{opcode:#04x}");
                assert_eq!(value(&cpu, "A"), u16::from(expect_a), "{opcode:#04x}");
                assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
                assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
                assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
                assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, opcodes);
    }

    #[test]
    fn nop_variants_read_the_operand_and_leave_flags() {
        let mut seen = Vec::new();
        for opcode in super::NOPS {
            seen.push(opcode);
            let (operand, x, cycles) = match opcode {
                0x1A | 0x3A | 0x5A | 0x7A | 0xDA | 0xFA => (vec![], 0, 2),
                0x80 | 0x82 | 0x89 | 0xC2 | 0xE2 => (vec![0x22], 0, 2),
                0x04 | 0x44 | 0x64 => (vec![0x40], 0, 3),
                0x14 | 0x34 | 0x54 | 0x74 | 0xD4 | 0xF4 => (vec![0x40], 2, 4),
                0x0C => (vec![0x34, 0x12], 0, 4),
                _ => (vec![0x00, 0x21], 1, 4),
            };
            let mut bytes = vec![opcode];
            bytes.extend(operand);
            let (cpu, got) = run(&bytes, x, 0x22, 0x33, 0x55, 0x41, &[]);
            assert_eq!(got, cycles, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x33, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), 0x22, "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0x61, "{opcode:#04x}");
            if matches!(opcode, 0x1C | 0x3C | 0x5C | 0x7C | 0xDC | 0xFC) {
                let (cpu, got) = run(&[opcode, 0xFF, 0x20], 1, 0x22, 0x33, 0x55, 0x41, &[]);
                assert_eq!(got, 5, "{opcode:#04x}");
                assert_eq!(cpu.pc, 0x1003, "{opcode:#04x}");
                assert_eq!(value(&cpu, "P"), 0x61, "{opcode:#04x}");
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, super::NOPS);
    }

    #[test]
    fn kil_stops_the_pc_and_later_steps_fetch_nothing() {
        let mut memory = Flat::new(0x10, false);
        memory.data[0] = 0x02;
        let reads = Rc::clone(&memory.reads);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x1000, 0x1010, memory)
            .unwrap();
        let mut cpu = M6502::new();
        cpu.pc = 0x1000;
        cpu.p = 0x24;
        cpu.set_bus(bus);
        assert_eq!(cpu.step(), 2);
        assert_eq!(reads.get(), 1);
        assert!(cpu.halted());
        assert_eq!(cpu.pc, 0x1000);
        assert_eq!(cpu.step(), 2);
        assert_eq!(reads.get(), 1);
        cpu.set_irq(true);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 2);
        assert_eq!(reads.get(), 1);
        assert_eq!(cpu.pc, 0x1000);

        let mut cpu = ready(0x1000, 0, 0);
        plant(&mut cpu, 0x1000, &[0x02]);
        plant(&mut cpu, 0xFFFC, &[0x34, 0x12]);
        assert_eq!(cpu.step(), 2);
        assert!(cpu.halted());
        cpu.reset();
        assert!(!cpu.halted());
        assert_eq!(cpu.pc, 0x1234);

        let mut seen = Vec::new();
        for opcode in super::KILS {
            seen.push(opcode);
            let mut cpu = ready(0x1000, 0x11, 0x22);
            cpu.a = 0x33;
            cpu.p = 0xE4;
            plant(&mut cpu, 0x1000, &[opcode]);
            assert_eq!(cpu.step(), 2, "{opcode:#04x}");
            assert!(cpu.halted(), "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0xE4, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x33, "{opcode:#04x}");
            assert_eq!(cpu.step(), 2, "{opcode:#04x}");
            assert_eq!(cpu.pc, 0x1000, "{opcode:#04x}");
        }
        seen.sort_unstable();
        assert_eq!(seen, super::KILS);
    }

    #[test]
    fn lax_loads_a_and_x() {
        let check = |opcode, operand: &[u8], x, y, patches: &[(u16, u8)], cycles| {
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(operand);
            let (cpu, got) = run(&bytes, x, y, 0x11, 0x55, 0x41, patches);
            assert_eq!(got, cycles, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x80, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), 0x80, "{opcode:#04x}");
            assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0xE1, "{opcode:#04x}");
        };
        check(0xA7, &[0x40], 0, 0, &[(0x0040, 0x80)], 3);
        check(0xB7, &[0x40], 0, 2, &[(0x0042, 0x80)], 4);
        check(0xAF, &[0x34, 0x12], 0, 0, &[(0x1234, 0x80)], 4);
        check(0xBF, &[0x00, 0x21], 0, 1, &[(0x2101, 0x80)], 4);
        check(0xBF, &[0xFF, 0x20], 0, 1, &[(0x2100, 0x80)], 5);
        check(
            0xA3,
            &[0x10],
            1,
            0,
            &[(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x80)],
            6,
        );
        check(
            0xB3,
            &[0x20],
            0,
            1,
            &[(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x80)],
            5,
        );
        check(
            0xB3,
            &[0x20],
            0,
            1,
            &[(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x80)],
            6,
        );
    }

    #[test]
    fn sax_stores_a_and_x() {
        let check = |opcode, operand: &[u8], x, y, patches: &[(u16, u8)], address, cycles| {
            let mut bytes = vec![opcode];
            bytes.extend_from_slice(operand);
            let (mut cpu, got) = run(&bytes, x, y, 0xFF, 0x55, 0x41, patches);
            assert_eq!(got, cycles, "{opcode:#04x}");
            assert_eq!(cpu.read_byte(address), x, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0xFF, "{opcode:#04x}");
            assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0x61, "{opcode:#04x}");
            assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
        };
        check(0x87, &[0x40], 0x0F, 0, &[], 0x0040, 3);
        check(0x97, &[0x40], 0x0F, 2, &[], 0x0042, 4);
        check(0x8F, &[0x34, 0x12], 0x0F, 0, &[], 0x1234, 4);
        check(
            0x83,
            &[0x10],
            0x01,
            0,
            &[(0x0011, 0x34), (0x0012, 0x12)],
            0x1234,
            6,
        );
    }

    #[test]
    fn slo_shifts_left_then_ors() {
        check_rmw(&super::SLOS, 0x81, 0x02, 0x0F, 0x61);
    }

    #[test]
    fn rla_rotates_left_then_ands() {
        check_rmw(&super::RLAS, 0x81, 0x02, 0x02, 0x61);
    }

    #[test]
    fn sre_shifts_right_then_eors() {
        check_rmw(&super::SRES, 0x81, 0x40, 0x4F, 0x61);
    }

    #[test]
    fn rra_rotates_right_then_adds() {
        check_rmw(&super::RRAS, 0x81, 0x40, 0x50, 0x20);
        let (mut cpu, cycles) = run(&[0x67, 0x40], 0, 0, 0x09, 0x55, 0x08, &[(0x0040, 0x01)]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x0040), 0x00);
        assert_eq!(value(&cpu, "A"), 0x10);
        assert_eq!(value(&cpu, "P"), 0x28);
    }

    #[test]
    fn dcp_decrements_then_compares() {
        check_rmw(&super::DCPS, 0x81, 0x80, 0x0F, 0xE0);
    }

    #[test]
    fn isc_increments_then_subtracts() {
        check_rmw(&super::ISCS, 0x81, 0x82, 0x8C, 0xE0);
        let (mut cpu, cycles) = run(&[0xE7, 0x40], 0, 0, 0x50, 0x55, 0x09, &[(0x0040, 0x1F)]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x0040), 0x20);
        assert_eq!(value(&cpu, "A"), 0x30);
        assert_eq!(value(&cpu, "P"), 0x29);
    }

    #[test]
    fn anc_ands_and_copies_bit_7_to_carry() {
        for opcode in super::ANCS {
            let (cpu, cycles) = run(&[opcode, 0xFF], 0, 0, 0x80, 0x55, 0x00, &[]);
            assert_eq!(cycles, 2, "{opcode:#04x}");
            assert_eq!(value(&cpu, "A"), 0x80, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0xA1, "{opcode:#04x}");
            let (cpu, _) = run(&[opcode, 0x0F], 0, 0, 0x0F, 0x55, 0x41, &[]);
            assert_eq!(value(&cpu, "A"), 0x0F, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0x60, "{opcode:#04x}");
            let (cpu, _) = run(&[opcode, 0x01], 0, 0, 0x80, 0x55, 0x41, &[]);
            assert_eq!(value(&cpu, "A"), 0x00, "{opcode:#04x}");
            assert_eq!(value(&cpu, "P"), 0x62, "{opcode:#04x}");
        }
    }

    #[test]
    fn alr_shifts_out_the_anded_low_bit() {
        let (cpu, cycles) = run(&[0x4B, 0xFF], 0, 0, 0x03, 0x55, 0x40, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x01);
        assert_eq!(value(&cpu, "P"), 0x61);
        let (cpu, _) = run(&[0x4B, 0x01], 0, 0, 0x01, 0x55, 0x40, &[]);
        assert_eq!(value(&cpu, "A"), 0x00);
        assert_eq!(value(&cpu, "P"), 0x63);
    }

    #[test]
    fn arr_rors_the_and_and_sets_carry_and_overflow_from_the_high_bits() {
        let (cpu, cycles) = run(&[0x6B, 0xFF], 0, 0, 0x80, 0x55, 0x01, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xC0);
        assert_eq!(value(&cpu, "P"), 0xE1);
        let (cpu, _) = run(&[0x6B, 0xFF], 0, 0, 0x80, 0x55, 0x09, &[]);
        assert_eq!(value(&cpu, "A"), 0xC0);
        assert_eq!(value(&cpu, "P"), 0xE9);
    }

    #[test]
    fn axs_subtracts_the_immediate_from_a_and_x() {
        let (cpu, cycles) = run(&[0xCB, 0x01], 0xFF, 0, 0xF0, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "X"), 0xEF);
        assert_eq!(value(&cpu, "A"), 0xF0);
        assert_eq!(value(&cpu, "P"), 0xA1);
        let (cpu, _) = run(&[0xCB, 0x10], 0x0F, 0, 0x0F, 0x55, 0x00, &[]);
        assert_eq!(value(&cpu, "X"), 0xFF);
        assert_eq!(value(&cpu, "A"), 0x0F);
        assert_eq!(value(&cpu, "P"), 0xA0);
        let (cpu, _) = run(&[0xCB, 0x0F], 0x0F, 0, 0xFF, 0x55, 0x00, &[]);
        assert_eq!(value(&cpu, "X"), 0x00);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "P"), 0x23);
    }

    #[test]
    fn las_loads_a_x_and_sp_with_the_and() {
        let (cpu, cycles) = run(
            &[0xBB, 0x00, 0x21],
            0,
            1,
            0x11,
            0x3C,
            0x41,
            &[(0x2101, 0xF0)],
        );
        assert_eq!(cycles, 4);
        assert_eq!(value(&cpu, "A"), 0x30);
        assert_eq!(value(&cpu, "X"), 0x30);
        assert_eq!(value(&cpu, "SP"), 0x30);
        assert_eq!(value(&cpu, "P"), 0x61);
        let (cpu, cycles) = run(
            &[0xBB, 0xFF, 0x20],
            0,
            1,
            0x11,
            0xFF,
            0x41,
            &[(0x2100, 0x80)],
        );
        assert_eq!(cycles, 5);
        assert_eq!(value(&cpu, "A"), 0x80);
        assert_eq!(value(&cpu, "X"), 0x80);
        assert_eq!(value(&cpu, "SP"), 0x80);
        assert_eq!(value(&cpu, "P"), 0xE1);
    }

    #[test]
    fn high_byte_stores_and_the_written_byte_with_high_plus_one() {
        let (mut cpu, cycles) = run(&[0x9F, 0x34, 0x12], 0xFF, 0, 0xFF, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x1234), 0x13);
        assert_eq!(value(&cpu, "P"), 0x61);
        assert_eq!(value(&cpu, "SP"), 0x55);
        let (mut cpu, cycles) = run(
            &[0x93, 0x20],
            0xFF,
            0,
            0xFF,
            0x55,
            0x41,
            &[(0x0020, 0x34), (0x0021, 0x12)],
        );
        assert_eq!(cycles, 6);
        assert_eq!(cpu.read_byte(0x1234), 0x13);
        let (mut cpu, cycles) = run(&[0x9F, 0xFF, 0x20], 0xFF, 1, 0xFF, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x2100), 0x22);
        let (mut cpu, cycles) = run(&[0x9F, 0xFF, 0xFE], 0xFF, 1, 0xFF, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0xFF00), 0x00);
        let (mut cpu, cycles) = run(&[0x9E, 0x34, 0x12], 0xF0, 0, 0x11, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x1234), 0x10);
        assert_eq!(value(&cpu, "A"), 0x11);
        let (mut cpu, cycles) = run(&[0x9C, 0x34, 0x12], 1, 0xF0, 0x11, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(cpu.read_byte(0x1235), 0x10);
        let (mut cpu, cycles) = run(&[0x9B, 0x34, 0x12], 0x0F, 0, 0xFF, 0x55, 0x41, &[]);
        assert_eq!(cycles, 5);
        assert_eq!(value(&cpu, "SP"), 0x0F);
        assert_eq!(cpu.read_byte(0x1234), 0x03);
        assert_eq!(value(&cpu, "A"), 0xFF);
        assert_eq!(value(&cpu, "X"), 0x0F);
        assert_eq!(value(&cpu, "P"), 0x61);
    }

    #[test]
    fn ane_and_lxa_and_with_the_constant() {
        let (cpu, cycles) = run(&[0x8B, 0xFF], 0x0F, 0, 0xFF, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0x0E);
        assert_eq!(value(&cpu, "X"), 0x0F);
        assert_eq!(value(&cpu, "P"), 0x20);
        let (cpu, cycles) = run(&[0xAB, 0xFF], 0x11, 0, 0xFF, 0x55, 0x00, &[]);
        assert_eq!(cycles, 2);
        assert_eq!(value(&cpu, "A"), 0xEE);
        assert_eq!(value(&cpu, "X"), 0xEE);
        assert_eq!(value(&cpu, "P"), 0xA0);
    }
}
