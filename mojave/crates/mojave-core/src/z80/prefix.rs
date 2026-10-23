//! `CB`, `ED`, and the `DD`/`FD` index prefixes.
use super::flags::*;
use super::primary::apply_alu;
use super::{IndexReg, Z80};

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
    4 + super::table::PRIMARY[usize::from(opcode)](cpu)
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
