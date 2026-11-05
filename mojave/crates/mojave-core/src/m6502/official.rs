//! Official handlers.
use super::alu::set_nz;
use super::{
    AddressMode, FLAG_B, FLAG_C, FLAG_D, FLAG_I, FLAG_N, FLAG_V, FLAG_Z, M6502, pull, push,
};

pub(super) fn nop(_cpu: &mut M6502) -> u32 {
    2
}

pub(super) fn load(cpu: &mut M6502) -> u32 {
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

pub(super) fn store(cpu: &mut M6502) -> u32 {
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

pub(super) fn transfer(cpu: &mut M6502) -> u32 {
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

pub(super) fn bit(cpu: &mut M6502) -> u32 {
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
pub(super) fn inc_dec(cpu: &mut M6502) -> u32 {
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

pub(super) fn shift(cpu: &mut M6502) -> u32 {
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

pub(super) fn jump(cpu: &mut M6502) -> u32 {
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

pub(super) fn branch(cpu: &mut M6502) -> u32 {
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

pub(super) fn flag(cpu: &mut M6502) -> u32 {
    match cpu.opcode {
        0x18 => cpu.p &= !FLAG_C,
        0x38 => cpu.p |= FLAG_C,
        0x58 => cpu.p &= !FLAG_I,
        0x78 => cpu.p |= FLAG_I,
        0xB8 => cpu.p &= !FLAG_V,
        0xD8 => cpu.p &= !FLAG_D,
        0xF8 if cpu.decimal_enabled() => cpu.p |= FLAG_D,
        _ => {}
    }
    2
}

pub(super) fn stack(cpu: &mut M6502) -> u32 {
    match cpu.opcode {
        0x48 => {
            push(cpu, cpu.a);
            3
        }
        0x08 => {
            push(cpu, cpu.p | FLAG_B | 0x20);
            3
        }
        0x68 => {
            cpu.a = pull(cpu);
            set_nz(cpu, cpu.a);
            4
        }
        0x28 => {
            let pulled = pull(cpu);
            cpu.p = (pulled | 0x20) & !FLAG_B;
            4
        }
        _ => 2,
    }
}
