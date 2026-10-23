use super::super::Z80;
use super::{step_bytes, value};
use crate::Bus;
use std::cell::RefCell;
use std::rc::Rc;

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
