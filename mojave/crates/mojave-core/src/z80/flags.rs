//! Flag bits for 8-bit results, rotates, `DAA`, shifts, `BIT`, and I/O.

pub(super) const FLAG_S: u8 = 0x80;
pub(super) const FLAG_Z: u8 = 0x40;
pub(super) const FLAG_H: u8 = 0x10;
pub(super) const FLAG_PV: u8 = 0x04;
pub(super) const FLAG_N: u8 = 0x02;
pub(super) const FLAG_C: u8 = 0x01;
/// Bits 3 and 5 of `F` copy the result byte on an 8-bit result.
pub(super) const FLAG_UNDOC: u8 = 0x28;
pub(super) const FLAG_SZPV_UNDOC: u8 = FLAG_S | FLAG_Z | FLAG_PV | FLAG_UNDOC;

pub(super) fn add_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
    let sum = u16::from(a) + u16::from(value) + u16::from(carry);
    let result = sum as u8;
    let half = (a & 0x0F) + (value & 0x0F) + carry > 0x0F;
    let overflow = ((a ^ result) & (value ^ result) & 0x80) != 0;
    (result, pack(result, half, overflow, false, sum > 0xFF))
}

pub(super) fn sub_flags(a: u8, value: u8, carry: u8) -> (u8, u8) {
    let diff = i16::from(a) - i16::from(value) - i16::from(carry);
    let result = diff as u8;
    let half = (a & 0x0F) < (value & 0x0F) + carry;
    let overflow = ((a ^ value) & (a ^ result) & 0x80) != 0;
    (result, pack(result, half, overflow, true, diff < 0))
}

pub(super) fn logic_flags(result: u8, half: bool) -> (u8, u8) {
    let parity = result.count_ones().is_multiple_of(2);
    (result, pack(result, half, parity, false, false))
}

pub(super) fn pack(result: u8, half: bool, pv: bool, subtract: bool, carry: bool) -> u8 {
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

pub(super) fn inc8(value: u8, flags: u8) -> (u8, u8) {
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

pub(super) fn dec8(value: u8, flags: u8) -> (u8, u8) {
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

pub(super) fn keep_rotate(result: u8, flags: u8, carry: u8) -> u8 {
    (flags & (FLAG_S | FLAG_Z | FLAG_PV)) | (result & FLAG_UNDOC) | carry
}

pub(super) fn rlca(a: u8, flags: u8) -> (u8, u8) {
    let carry = a >> 7;
    let result = (a << 1) | carry;
    (result, keep_rotate(result, flags, carry))
}

pub(super) fn rrca(a: u8, flags: u8) -> (u8, u8) {
    let carry = a & FLAG_C;
    let result = (a >> 1) | (carry << 7);
    (result, keep_rotate(result, flags, carry))
}

pub(super) fn rla(a: u8, flags: u8) -> (u8, u8) {
    let carry = a >> 7;
    let result = (a << 1) | (flags & FLAG_C);
    (result, keep_rotate(result, flags, carry))
}

pub(super) fn rra(a: u8, flags: u8) -> (u8, u8) {
    let carry = a & FLAG_C;
    let result = (a >> 1) | ((flags & FLAG_C) << 7);
    (result, keep_rotate(result, flags, carry))
}

pub(super) fn cpl(a: u8, flags: u8) -> (u8, u8) {
    let result = !a;
    let kept = flags & (FLAG_S | FLAG_Z | FLAG_PV | FLAG_C);
    (result, kept | FLAG_H | FLAG_N | (result & FLAG_UNDOC))
}

pub(super) fn scf(a: u8, flags: u8) -> (u8, u8) {
    let kept = flags & (FLAG_S | FLAG_Z | FLAG_PV);
    (a, kept | FLAG_C | (a & FLAG_UNDOC))
}

pub(super) fn ccf(a: u8, flags: u8) -> (u8, u8) {
    let mut out = (flags & (FLAG_S | FLAG_Z | FLAG_PV)) | (a & FLAG_UNDOC);
    if flags & FLAG_C == 0 {
        out |= FLAG_C;
    } else {
        out |= FLAG_H;
    }
    (a, out)
}

pub(super) fn daa(a: u8, flags: u8) -> (u8, u8) {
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

pub(super) fn shift(op: u8, value: u8, old: u8) -> (u8, u8) {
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

pub(super) fn shift_flags(result: u8, carry: bool) -> u8 {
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

pub(super) fn bit_flags(n: u8, value: u8, old: u8, memory: bool, wz: u16) -> u8 {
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

pub(super) fn io_flags(value: u8, old: u8) -> u8 {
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

pub(super) fn nibble_flags(value: u8, old: u8) -> u8 {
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
