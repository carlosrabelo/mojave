use super::super::table::{BRANCHES, FLAGS, INC_DECS, LOADS, SHIFTS, STACKS, STORES};
use super::{flags_of, plant, ready, run, value};
use crate::Cpu;

#[test]
fn loads_set_n_and_z_and_keep_carry_and_overflow() {
    let mut seen = Vec::new();
    let mut check =
        |opcode, operand: &[u8], x, y, patches: &[(u16, u8)], loaded, cycles, register: &str| {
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
    assert_eq!(seen, LOADS);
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
    assert_eq!(seen, STORES);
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

    for opcode in INC_DECS {
        check(opcode, false);
        if matches!(opcode, 0xDE | 0xFE) {
            check(opcode, true);
        }
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, INC_DECS);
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

    for opcode in SHIFTS {
        check(opcode, false);
        if opcode & 0x1F == 0x1E {
            check(opcode, true);
        }
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, SHIFTS);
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
    assert_eq!(seen, BRANCHES);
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
    assert_eq!(seen, FLAGS);
}

#[test]
fn stack_ops_push_and_pull_a_and_p() {
    let mut seen = Vec::new();

    let (mut cpu, cycles) = run(&[0x48], 0x11, 0x22, 0x80, 0xFF, 0x01, &[]);
    seen.push(0x48);
    assert_eq!(cycles, 3);
    assert_eq!(cpu.pc, 0x1001);
    assert_eq!(value(&cpu, "SP"), 0xFE);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "P"), 0x21);
    assert_eq!(value(&cpu, "X"), 0x11);
    assert_eq!(value(&cpu, "Y"), 0x22);
    assert_eq!(cpu.read_byte(0x01FF), 0x80);
    plant(&mut cpu, 0x1001, &[0x68]);
    seen.push(0x68);
    assert_eq!(cpu.step(), 4);
    assert_eq!(cpu.pc, 0x1002);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "SP"), 0xFF);
    assert_eq!(value(&cpu, "P"), 0xA1);

    let (mut cpu, _) = run(&[0x48], 0x11, 0x22, 0x00, 0xFF, 0x01, &[]);
    plant(&mut cpu, 0x1001, &[0x68]);
    assert_eq!(cpu.step(), 4);
    assert_eq!(value(&cpu, "A"), 0);
    assert_eq!(value(&cpu, "P"), 0x23);

    let (mut cpu, cycles) = run(&[0x48], 0x11, 0x22, 0x33, 0x00, 0x41, &[]);
    assert_eq!(cycles, 3);
    assert_eq!(value(&cpu, "SP"), 0xFF);
    assert_eq!(cpu.read_byte(0x0100), 0x33);

    let (mut cpu, cycles) = run(&[0x08], 0x11, 0x22, 0x33, 0xFF, 0x80, &[]);
    seen.push(0x08);
    assert_eq!(cycles, 3);
    assert_eq!(value(&cpu, "SP"), 0xFE);
    assert_eq!(value(&cpu, "P"), 0xA0);
    assert_eq!(cpu.read_byte(0x01FF), 0xB0);
    plant(&mut cpu, 0x1001, &[0x28]);
    seen.push(0x28);
    assert_eq!(cpu.step(), 4);
    assert_eq!(value(&cpu, "SP"), 0xFF);
    assert_eq!(value(&cpu, "P"), 0xA0);
    assert_eq!(value(&cpu, "A"), 0x33);

    let (cpu, cycles) = run(&[0x28], 0x11, 0x22, 0x33, 0xFE, 0x00, &[(0x01FF, 0x03)]);
    assert_eq!(cycles, 4);
    assert_eq!(value(&cpu, "P"), 0x23);
    assert_eq!(value(&cpu, "SP"), 0xFF);
    assert_eq!(value(&cpu, "A"), 0x33);

    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, STACKS);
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
