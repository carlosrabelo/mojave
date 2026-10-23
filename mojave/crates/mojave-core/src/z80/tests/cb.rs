use super::super::Z80;
use super::{step_bytes, value};
use crate::Bus;
use std::cell::RefCell;
use std::rc::Rc;

#[test]
fn every_cb_opcode_reports_its_cycles_and_bumps_r_twice() {
    for opcode in 0u16..=255 {
        let opcode = opcode as u8;
        let (cpu, _, cycles) = step_bytes(&[0xCB, opcode], |cpu| cpu.hl = 0x0200);
        let expected = if opcode & 7 != 6 {
            8
        } else if opcode >> 6 == 1 {
            12
        } else {
            15
        };
        assert_eq!(cycles, expected, "{opcode:#04x}");
        assert_eq!(cpu.pc, 2, "{opcode:#04x}");
        assert_eq!(value(&cpu, "R"), 2, "{opcode:#04x}");
    }
}

fn run_cb(opcode: u8, prepare: impl FnOnce(&mut Z80)) -> (Z80, Rc<RefCell<Bus>>, u32) {
    step_bytes(&[0xCB, opcode], prepare)
}

#[test]
fn cb_shifts_follow_the_result_and_sll_inserts_a_one() {
    let (cpu, _, cycles) = run_cb(0x07, |cpu| cpu.af = 0x8128);
    assert_eq!(cycles, 8);
    assert_eq!(value(&cpu, "A"), 0x03);
    assert_eq!(value(&cpu, "F"), 0x05);

    let (cpu, _, _) = run_cb(0x07, |cpu| cpu.af = 0x0012);
    assert_eq!(value(&cpu, "A"), 0x00);
    assert_eq!(value(&cpu, "F"), 0x44);

    let (cpu, _, _) = run_cb(0x0F, |cpu| cpu.af = 0x0128);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "F"), 0x81);

    let (cpu, _, _) = run_cb(0x17, |cpu| cpu.af = 0x7F28);
    assert_eq!(value(&cpu, "A"), 0xFE);
    assert_eq!(value(&cpu, "F"), 0xA8);

    let (cpu, _, _) = run_cb(0x1F, |cpu| cpu.af = 0x0129);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "F"), 0x81);

    let (cpu, _, _) = run_cb(0x27, |cpu| cpu.af = 0x8028);
    assert_eq!(value(&cpu, "A"), 0x00);
    assert_eq!(value(&cpu, "F"), 0x45);

    let (cpu, _, _) = run_cb(0x2F, |cpu| cpu.af = 0x8128);
    assert_eq!(value(&cpu, "A"), 0xC0);
    assert_eq!(value(&cpu, "F"), 0x85);

    let (cpu, _, _) = run_cb(0x37, |cpu| cpu.af = 0x803A);
    assert_eq!(value(&cpu, "A"), 0x01);
    assert_eq!(value(&cpu, "F"), 0x01);

    let (cpu, _, _) = run_cb(0x37, |cpu| cpu.af = 0x7F00);
    assert_eq!(value(&cpu, "A"), 0xFF);
    assert_eq!(value(&cpu, "F"), 0xAC);

    let (cpu, _, _) = run_cb(0x3F, |cpu| cpu.af = 0x8128);
    assert_eq!(value(&cpu, "A"), 0x40);
    assert_eq!(value(&cpu, "F"), 0x01);

    let (cpu, _, cycles) = run_cb(0x00, |cpu| {
        cpu.bc = 0x8100;
        cpu.af = 0x0028;
        cpu.r = 0xFF;
    });
    assert_eq!(cycles, 8);
    assert_eq!(cpu.bc, 0x0300);
    assert_eq!(value(&cpu, "F"), 0x05);
    assert_eq!(value(&cpu, "R"), 0x81);

    for (opcode, plant) in [(0x01u8, 0u8), (0x02, 1), (0x03, 2), (0x04, 3), (0x05, 4)] {
        let (cpu, _, _) = run_cb(opcode, |cpu| {
            cpu.af = 0x0028;
            match plant {
                0 => cpu.bc = 0x0081,
                1 => cpu.de = 0x8100,
                2 => cpu.de = 0x0081,
                3 => cpu.hl = 0x8100,
                _ => cpu.hl = 0x0081,
            }
        });
        let got = match plant {
            0 => cpu.bc,
            1 => cpu.de,
            2 => cpu.de,
            3 => cpu.hl,
            _ => cpu.hl,
        };
        let expected = match plant {
            0 | 2 | 4 => 0x0003,
            _ => 0x0300,
        };
        assert_eq!(got, expected, "{opcode:#04x}");
        assert_eq!(value(&cpu, "F"), 0x05, "{opcode:#04x}");
    }

    let (cpu, bus, cycles) = run_cb(0x06, |cpu| {
        cpu.hl = 0x0200;
        cpu.af = 0x0028;
        cpu.write_byte(0x0200, 0x81);
    });
    assert_eq!(cycles, 15);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x03);
    assert_eq!(value(&cpu, "F"), 0x05);

    let (_, bus, cycles) = run_cb(0x36, |cpu| {
        cpu.hl = 0x0200;
        cpu.write_byte(0x0200, 0x00);
    });
    assert_eq!(cycles, 15);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
}

#[test]
fn bit_set_and_res_use_the_named_bit() {
    for n in 0u8..8 {
        let opcode = 0x40 + n * 8 + 7;
        let (cpu, _, cycles) = run_cb(opcode, |cpu| cpu.af = u16::from(1u8 << n) << 8);
        assert_eq!(cycles, 8, "{opcode:#04x}");
        assert_eq!(value(&cpu, "A"), u16::from(1u8 << n), "{opcode:#04x}");
        let mut flags = 0x10u16;
        if n == 3 {
            flags |= 0x08;
        }
        if n == 5 {
            flags |= 0x20;
        }
        if n == 7 {
            flags |= 0x80;
        }
        assert_eq!(value(&cpu, "F"), flags, "{opcode:#04x}");
    }

    let (cpu, _, _) = run_cb(0x47, |cpu| cpu.af = 0x0001);
    assert_eq!(value(&cpu, "A"), 0x00);
    assert_eq!(value(&cpu, "F"), 0x55);

    let (cpu, _, _) = run_cb(0x47, |cpu| cpu.af = 0x0101);
    assert_eq!(value(&cpu, "A"), 0x01);
    assert_eq!(value(&cpu, "F"), 0x11);

    let (cpu, bus, cycles) = run_cb(0x46, |cpu| {
        cpu.hl = 0x0200;
        cpu.wz = 0x2800;
        cpu.af = 0x0001;
        cpu.write_byte(0x0200, 0x01);
    });
    assert_eq!(cycles, 12);
    assert_eq!(value(&cpu, "F"), 0x39);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x01);

    let (cpu, _, _) = run_cb(0x7E, |cpu| {
        cpu.hl = 0x0200;
        cpu.wz = 0x2800;
        cpu.write_byte(0x0200, 0x80);
    });
    assert_eq!(value(&cpu, "F"), 0xB8);

    let (cpu, _, cycles) = run_cb(0xC0, |cpu| {
        cpu.bc = 0x0000;
        cpu.af = 0x00FF;
    });
    assert_eq!(cycles, 8);
    assert_eq!(cpu.bc, 0x0100);
    assert_eq!(value(&cpu, "F"), 0xFF);

    let (cpu, _, _) = run_cb(0xB8, |cpu| {
        cpu.bc = 0x8000;
        cpu.af = 0x00FF;
    });
    assert_eq!(cpu.bc, 0x0000);
    assert_eq!(value(&cpu, "F"), 0xFF);

    let (cpu, bus, cycles) = run_cb(0xC6, |cpu| {
        cpu.hl = 0x0200;
        cpu.af = 0x00FF;
        cpu.write_byte(0x0200, 0x00);
    });
    assert_eq!(cycles, 15);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
    assert_eq!(value(&cpu, "F"), 0xFF);

    let (cpu, bus, _) = run_cb(0x86, |cpu| {
        cpu.hl = 0x0200;
        cpu.af = 0x00FF;
        cpu.write_byte(0x0200, 0x01);
    });
    assert_eq!(bus.borrow_mut().read(0x0200), 0x00);
    assert_eq!(value(&cpu, "F"), 0xFF);
}
