use super::{step_bytes, value};
use crate::Cpu;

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
