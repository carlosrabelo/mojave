//! Binary ALU, decimal ALU, and compare.
use super::{AddressMode, FLAG_C, FLAG_D, FLAG_N, FLAG_V, FLAG_Z, M6502};

pub(super) fn set_nz(cpu: &mut M6502, value: u8) {
    cpu.p &= !(FLAG_N | FLAG_Z);
    if value & FLAG_N != 0 {
        cpu.p |= FLAG_N;
    }
    if value == 0 {
        cpu.p |= FLAG_Z;
    }
}

pub(super) fn alu(cpu: &mut M6502) -> u32 {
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

pub(super) fn add_operand(cpu: &mut M6502, value: u8, subtract: bool) {
    let original = cpu.a;
    let carry = cpu.p & FLAG_C;
    let decimal = cpu.decimal_enabled() && (cpu.p & FLAG_D) != 0;
    if subtract {
        binary_add(cpu, !value);
        if decimal {
            cpu.a = decimal_sbc(original, value, carry);
        }
        return;
    }
    if decimal {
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

pub(super) fn compare(cpu: &mut M6502) -> u32 {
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

pub(super) fn set_compare(cpu: &mut M6502, register: u8, value: u8) {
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

pub(super) fn set_carry(cpu: &mut M6502, carry: bool) {
    cpu.p &= !FLAG_C;
    if carry {
        cpu.p |= FLAG_C;
    }
}
