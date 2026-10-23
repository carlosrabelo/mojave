use super::super::table::{ALU, COMPARES};
use super::{run, value};

#[test]
fn binary_alu_sets_n_z_and_adc_sbc_also_set_carry_and_overflow() {
    let (cpu, cycles) = run(&[0x29, 0x0F], 0, 0, 0xFF, 0x55, 0x41, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0x0F);
    assert_eq!(value(&cpu, "P"), 0x61);

    let (cpu, cycles) = run(&[0x09, 0x0F], 0, 0, 0xF0, 0x55, 0x41, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xFF);
    assert_eq!(value(&cpu, "P"), 0xE1);

    let (cpu, cycles) = run(&[0x49, 0xFF], 0, 0, 0x0F, 0x55, 0x41, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xF0);
    assert_eq!(value(&cpu, "P"), 0xE1);

    let (cpu, cycles) = run(&[0x69, 0x01], 0, 0, 0xFF, 0x55, 0x00, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0x00);
    assert_eq!(value(&cpu, "P"), 0x23);

    let (cpu, cycles) = run(&[0x69, 0x50], 0, 0, 0x50, 0x55, 0x00, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xA0);
    assert_eq!(value(&cpu, "P"), 0xE0);

    let (cpu, cycles) = run(&[0xE9, 0x01], 0, 0, 0x00, 0x55, 0x00, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xFE);
    assert_eq!(value(&cpu, "P"), 0xA0);

    let (cpu, cycles) = run(&[0xE9, 0x01], 0, 0, 0x80, 0x55, 0x01, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0x7F);
    assert_eq!(value(&cpu, "P"), 0x61);
    assert_eq!(value(&cpu, "X"), 0);
    assert_eq!(value(&cpu, "SP"), 0x55);

    let (cpu, cycles) = run(&[0x69, 0x01], 0, 0, 0x09, 0x55, 0x08, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(value(&cpu, "P"), 0x28);
}

#[test]
fn decimal_adc_and_sbc_keep_nmos_results_for_valid_and_invalid_bcd() {
    // opcode, A, operand, P in, A out, P out. P includes the decimal flag.
    let cases = [
        (0x69, 0x09, 0x01, 0x08, 0x10, 0x28),
        (0x69, 0x99, 0x01, 0x08, 0x00, 0xA9),
        (0x69, 0x50, 0x50, 0x08, 0x00, 0xE9),
        (0x69, 0x00, 0x00, 0x08, 0x00, 0x2A),
        (0x69, 0x58, 0x46, 0x09, 0x05, 0xE9),
        (0x69, 0x89, 0x76, 0x08, 0x65, 0x29),
        (0x69, 0x89, 0x76, 0x09, 0x66, 0x2B),
        (0x69, 0x93, 0x82, 0x08, 0x75, 0x69),
        (0x69, 0x0A, 0x00, 0x08, 0x10, 0x28),
        (0x69, 0x0F, 0x01, 0x08, 0x16, 0x28),
        (0x69, 0x80, 0xF0, 0x08, 0xD0, 0x69),
        (0x69, 0x80, 0xFA, 0x08, 0xE0, 0xA9),
        (0x69, 0xF0, 0x10, 0x08, 0x60, 0x2B),
        (0xE9, 0x00, 0x01, 0x09, 0x99, 0xA8),
        (0xE9, 0x46, 0x12, 0x09, 0x34, 0x29),
        (0xE9, 0x90, 0x0F, 0x09, 0x8B, 0xA9),
    ];
    for (opcode, a, operand, flags, expect_a, expect_p) in cases {
        let (cpu, cycles) = run(&[opcode, operand], 0, 0, a, 0x55, flags, &[]);
        assert_eq!(cycles, 2, "opcode {opcode:#04X}");
        assert_eq!(
            value(&cpu, "A"),
            expect_a,
            "opcode {opcode:#04X} a {a:#04X}"
        );
        assert_eq!(
            value(&cpu, "P"),
            expect_p,
            "opcode {opcode:#04X} a {a:#04X}"
        );
        assert_eq!(value(&cpu, "X"), 0);
        assert_eq!(value(&cpu, "SP"), 0x55);
    }
}

#[test]
fn every_alu_opcode_uses_its_operand_and_cycle_count() {
    let mut seen = Vec::new();
    let mut check = |opcode: u8, crossed: bool| {
        seen.push(opcode);
        let kind = if opcode == 0xEB { 0x09 } else { opcode & 0x1F };
        let (operand, x, y, patches) = match (kind, crossed) {
            (0x09, _) => (vec![0x22], 0, 0, vec![]),
            (0x05, _) => (vec![0x40], 0, 0, vec![(0x0040, 0x22)]),
            (0x15, _) => (vec![0x40], 2, 0, vec![(0x0042, 0x22)]),
            (0x0D, _) => (vec![0x34, 0x12], 0, 0, vec![(0x1234, 0x22)]),
            (0x1D, false) => (vec![0x00, 0x21], 1, 0, vec![(0x2101, 0x22)]),
            (0x1D, true) => (vec![0xFF, 0x20], 1, 0, vec![(0x2100, 0x22)]),
            (0x19, false) => (vec![0x00, 0x21], 0, 1, vec![(0x2101, 0x22)]),
            (0x19, true) => (vec![0xFF, 0x20], 0, 1, vec![(0x2100, 0x22)]),
            (0x01, _) => (
                vec![0x10],
                1,
                0,
                vec![(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x22)],
            ),
            (0x11, false) => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x22)],
            ),
            (0x11, true) => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x22)],
            ),
            _ => panic!("{opcode:#04x}"),
        };
        let base = match kind {
            0x09 => 2,
            0x05 => 3,
            0x15 | 0x0D | 0x1D | 0x19 => 4,
            0x01 => 6,
            0x11 => 5,
            _ => panic!("{opcode:#04x}"),
        };
        let cycles = base + u32::from(crossed);
        let (expect_a, expect_p) = match opcode & 0xE0 {
            0x20 => (0x20, 0x61),
            0x00 => (0xF2, 0xE1),
            0x40 => (0xD2, 0xE1),
            0x60 => (0x13, 0x21),
            0xE0 => (0xCE, 0xA1),
            _ => panic!("{opcode:#04x}"),
        };
        let mut bytes = vec![opcode];
        bytes.extend_from_slice(&operand);
        let (cpu, got) = run(&bytes, x, y, 0xF0, 0x55, 0x41, &patches);
        assert_eq!(got, cycles, "{opcode:#04x} crossed={crossed}");
        assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
        assert_eq!(value(&cpu, "A"), expect_a, "{opcode:#04x}");
        assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
        assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
        assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
    };

    for opcode in ALU {
        check(opcode, false);
        if matches!(opcode & 0x1F, 0x11 | 0x19 | 0x1D) {
            check(opcode, true);
        }
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, ALU);
}

#[test]
fn compare_sets_n_z_c_without_writing_the_register() {
    let (cpu, cycles) = run(&[0xC9, 0xF0], 0x11, 0x22, 0xF0, 0x55, 0x40, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xF0);
    assert_eq!(value(&cpu, "P"), 0x63);
    assert_eq!(value(&cpu, "X"), 0x11);
    assert_eq!(value(&cpu, "Y"), 0x22);

    let (cpu, cycles) = run(&[0xC9, 0xF1], 0x11, 0x22, 0xF0, 0x55, 0x40, &[]);
    assert_eq!(cycles, 2);
    assert_eq!(value(&cpu, "A"), 0xF0);
    assert_eq!(value(&cpu, "P"), 0xE0);

    let mut seen = Vec::new();
    let mut check = |opcode: u8, crossed: bool| {
        seen.push(opcode);
        let kind = match opcode {
            0xE0 | 0xC0 => 0x09,
            0xE4 | 0xC4 => 0x05,
            0xEC | 0xCC => 0x0D,
            _ => opcode & 0x1F,
        };
        let (operand, mut x, mut y, patches) = match (kind, crossed) {
            (0x09, _) => (vec![0x22], 0, 0, vec![]),
            (0x05, _) => (vec![0x40], 0, 0, vec![(0x0040, 0x22)]),
            (0x15, _) => (vec![0x40], 2, 0, vec![(0x0042, 0x22)]),
            (0x0D, _) => (vec![0x34, 0x12], 0, 0, vec![(0x1234, 0x22)]),
            (0x1D, false) => (vec![0x00, 0x21], 1, 0, vec![(0x2101, 0x22)]),
            (0x1D, true) => (vec![0xFF, 0x20], 1, 0, vec![(0x2100, 0x22)]),
            (0x19, false) => (vec![0x00, 0x21], 0, 1, vec![(0x2101, 0x22)]),
            (0x19, true) => (vec![0xFF, 0x20], 0, 1, vec![(0x2100, 0x22)]),
            (0x01, _) => (
                vec![0x10],
                1,
                0,
                vec![(0x0011, 0x34), (0x0012, 0x12), (0x1234, 0x22)],
            ),
            (0x11, false) => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0x00), (0x0021, 0x21), (0x2101, 0x22)],
            ),
            (0x11, true) => (
                vec![0x20],
                0,
                1,
                vec![(0x0020, 0xFF), (0x0021, 0x20), (0x2100, 0x22)],
            ),
            _ => panic!("{opcode:#04x}"),
        };
        let base = match kind {
            0x09 => 2,
            0x05 => 3,
            0x15 | 0x0D | 0x1D | 0x19 => 4,
            0x01 => 6,
            0x11 => 5,
            _ => panic!("{opcode:#04x}"),
        };
        let (a, expect_p) = match opcode {
            0xE0 | 0xE4 | 0xEC => {
                x = 0x80;
                (0x11, 0x61)
            }
            0xC0 | 0xC4 | 0xCC => {
                y = 0x01;
                (0x11, 0xE0)
            }
            _ => (0xF0, 0xE1),
        };
        let mut bytes = vec![opcode];
        bytes.extend_from_slice(&operand);
        let (cpu, got) = run(&bytes, x, y, a, 0x55, 0x40, &patches);
        assert_eq!(got, base + u32::from(crossed), "{opcode:#04x}");
        assert_eq!(cpu.pc, 0x1000 + bytes.len() as u16, "{opcode:#04x}");
        assert_eq!(value(&cpu, "A"), u16::from(a), "{opcode:#04x}");
        assert_eq!(value(&cpu, "X"), u16::from(x), "{opcode:#04x}");
        assert_eq!(value(&cpu, "Y"), u16::from(y), "{opcode:#04x}");
        assert_eq!(value(&cpu, "P"), expect_p, "{opcode:#04x}");
        assert_eq!(value(&cpu, "SP"), 0x55, "{opcode:#04x}");
    };

    for opcode in COMPARES {
        check(opcode, false);
        if matches!(opcode, 0xD1 | 0xD9 | 0xDD) {
            check(opcode, true);
        }
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen, COMPARES);
}
