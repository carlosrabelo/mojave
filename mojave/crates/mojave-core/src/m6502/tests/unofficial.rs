use super::super::M6502;
use super::super::table::{ANCS, DCPS, ISCS, KILS, NOPS, RLAS, RRAS, SLOS, SRES};
use super::{Flat, plant, ready, run, value};
use crate::{Bus, Cpu};
use std::cell::RefCell;
use std::rc::Rc;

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
    for opcode in NOPS {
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
    assert_eq!(seen, NOPS);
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
    for opcode in KILS {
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
    assert_eq!(seen, KILS);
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
    check_rmw(&SLOS, 0x81, 0x02, 0x0F, 0x61);
}

#[test]
fn rla_rotates_left_then_ands() {
    check_rmw(&RLAS, 0x81, 0x02, 0x02, 0x61);
}

#[test]
fn sre_shifts_right_then_eors() {
    check_rmw(&SRES, 0x81, 0x40, 0x4F, 0x61);
}

#[test]
fn rra_rotates_right_then_adds() {
    check_rmw(&RRAS, 0x81, 0x40, 0x50, 0x20);
    let (mut cpu, cycles) = run(&[0x67, 0x40], 0, 0, 0x09, 0x55, 0x08, &[(0x0040, 0x01)]);
    assert_eq!(cycles, 5);
    assert_eq!(cpu.read_byte(0x0040), 0x00);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(value(&cpu, "P"), 0x28);
}

#[test]
fn dcp_decrements_then_compares() {
    check_rmw(&DCPS, 0x81, 0x80, 0x0F, 0xE0);
}

#[test]
fn isc_increments_then_subtracts() {
    check_rmw(&ISCS, 0x81, 0x82, 0x8C, 0xE0);
    let (mut cpu, cycles) = run(&[0xE7, 0x40], 0, 0, 0x50, 0x55, 0x09, &[(0x0040, 0x1F)]);
    assert_eq!(cycles, 5);
    assert_eq!(cpu.read_byte(0x0040), 0x20);
    assert_eq!(value(&cpu, "A"), 0x30);
    assert_eq!(value(&cpu, "P"), 0x29);
}

#[test]
fn anc_ands_and_copies_bit_7_to_carry() {
    for opcode in ANCS {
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
