//! Unprefixed handlers. `CB`, `ED`, `DD`, and `FD` live in `prefix`.
use super::Z80;
use super::flags::*;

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

pub(super) fn apply_alu(cpu: &mut Z80, y: u8, value: u8) {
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
