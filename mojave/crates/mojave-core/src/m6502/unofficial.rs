//! Unofficial NMOS opcodes, including `KIL`.
use super::alu::{add_operand, set_carry, set_compare, set_nz};
use super::{AddressMode, FLAG_C, FLAG_N, FLAG_V, M6502};

pub(super) fn rmw_alu(cpu: &mut M6502) -> u32 {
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

pub(super) fn unofficial_nop(cpu: &mut M6502) -> u32 {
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

pub(super) fn kil(cpu: &mut M6502) -> u32 {
    cpu.pc = cpu.pc.wrapping_sub(1);
    cpu.halted = true;
    2
}

pub(super) fn lax(cpu: &mut M6502) -> u32 {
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

pub(super) fn sax(cpu: &mut M6502) -> u32 {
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

pub(super) fn anc(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    cpu.a &= value;
    set_nz(cpu, cpu.a);
    set_carry(cpu, (cpu.a & FLAG_N) != 0);
    2
}

pub(super) fn alr(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let anded = cpu.a & value;
    cpu.a = anded >> 1;
    set_nz(cpu, cpu.a);
    set_carry(cpu, (anded & FLAG_C) != 0);
    2
}

pub(super) fn arr(cpu: &mut M6502) -> u32 {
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

pub(super) fn axs(cpu: &mut M6502) -> u32 {
    let value = cpu.operand(AddressMode::Immediate, false).address as u8;
    let combined = cpu.a & cpu.x;
    set_compare(cpu, combined, value);
    cpu.x = combined.wrapping_sub(value);
    2
}

pub(super) fn las(cpu: &mut M6502) -> u32 {
    let operand = cpu.operand(AddressMode::AbsoluteY, false);
    let value = cpu.read_byte(operand.address) & cpu.sp;
    cpu.a = value;
    cpu.x = value;
    cpu.sp = value;
    set_nz(cpu, value);
    4 + operand.extra
}

pub(super) fn high_store(cpu: &mut M6502) -> u32 {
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

pub(super) fn unstable(cpu: &mut M6502) -> u32 {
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
