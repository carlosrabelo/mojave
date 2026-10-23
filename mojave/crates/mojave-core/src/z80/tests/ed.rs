use super::super::Z80;
use super::{attach_logged_port, plant_port};
use super::{step_bytes, value};
use crate::Bus;
use std::cell::RefCell;
use std::rc::Rc;

fn run_ed(second: u8, tail: &[u8], prepare: impl FnOnce(&mut Z80)) -> (Z80, Rc<RefCell<Bus>>, u32) {
    let mut bytes = vec![0xED, second];
    bytes.extend_from_slice(tail);
    step_bytes(&bytes, prepare)
}

#[test]
fn ed_in_and_out_use_bc() {
    let reads = Rc::new(RefCell::new(Vec::new()));
    let writes = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0x40, &[], {
        let reads = Rc::clone(&reads);
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x1234;
            cpu.af = 0x0029;
            plant_port(cpu, 0x80, reads, writes);
        }
    });
    assert_eq!(cycles, 12);
    assert_eq!(cpu.bc, 0x8034);
    assert_eq!(value(&cpu, "F"), 0x81);
    assert_eq!(cpu.pc, 2);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(reads.borrow().as_slice(), &[0x1234]);

    let reads = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0x48, &[], {
        let reads = Rc::clone(&reads);
        move |cpu| {
            cpu.bc = 0x0007;
            plant_port(cpu, 0x00, reads, Rc::new(RefCell::new(Vec::new())));
        }
    });
    assert_eq!(cycles, 12);
    assert_eq!(cpu.bc, 0x0000);
    assert_eq!(value(&cpu, "F"), 0x44);
    assert_eq!(reads.borrow().as_slice(), &[0x0007]);

    for (opcode, plant) in [(0x50u8, 0u8), (0x58, 1), (0x60, 2), (0x68, 3), (0x78, 4)] {
        let (cpu, _, _) = run_ed(opcode, &[], |cpu| {
            cpu.bc = 0x0010;
            attach_logged_port(&cpu.bus(), 0x11);
        });
        let got = match plant {
            0 => cpu.de >> 8,
            1 => u16::from(cpu.de as u8),
            2 => cpu.hl >> 8,
            3 => u16::from(cpu.hl as u8),
            _ => value(&cpu, "A"),
        };
        assert_eq!(got, 0x11, "{opcode:#04x}");
        assert_eq!(cpu.bc, 0x0010, "{opcode:#04x}");
    }

    let writes = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0x41, &[], {
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x1122;
            cpu.af = 0x00FF;
            plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
        }
    });
    assert_eq!(cycles, 12);
    assert_eq!(value(&cpu, "F"), 0xFF);
    assert_eq!(writes.borrow().as_slice(), &[(0x1122, 0x11)]);

    let writes = Rc::new(RefCell::new(Vec::new()));
    let (_, _, _) = run_ed(0x49, &[], {
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x1122;
            plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
        }
    });
    assert_eq!(writes.borrow().as_slice(), &[(0x1122, 0x22)]);

    for (opcode, plant, expected) in [
        (0x51u8, 0u8, 0x33u8),
        (0x59, 1, 0x44),
        (0x61, 2, 0x55),
        (0x69, 3, 0x66),
        (0x79, 4, 0x77),
    ] {
        let writes = Rc::new(RefCell::new(Vec::new()));
        let (_, _, _) = run_ed(opcode, &[], {
            let writes = Rc::clone(&writes);
            move |cpu| {
                cpu.bc = 0x0008;
                match plant {
                    0 => cpu.de = 0x3300,
                    1 => cpu.de = 0x0044,
                    2 => cpu.hl = 0x5500,
                    3 => cpu.hl = 0x0066,
                    _ => cpu.af = 0x7700,
                }
                plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
            }
        });
        assert_eq!(
            writes.borrow().as_slice(),
            &[(0x0008, expected)],
            "{opcode:#04x}"
        );
    }
}

#[test]
fn ed_adc_and_sbc_hl_set_sixteen_bit_flags() {
    let (cpu, _, cycles) = run_ed(0x4A, &[], |cpu| {
        cpu.hl = 0x0FFF;
        cpu.bc = 0x0001;
        cpu.af = 0x0028;
    });
    assert_eq!(cycles, 15);
    assert_eq!(cpu.hl, 0x1000);
    assert_eq!(value(&cpu, "F"), 0x38);

    let (cpu, _, _) = run_ed(0x4A, &[], |cpu| {
        cpu.hl = 0xFFFF;
        cpu.bc = 0x0000;
        cpu.af = 0x0001;
    });
    assert_eq!(cpu.hl, 0x0000);
    assert_eq!(value(&cpu, "F"), 0x51);

    let (cpu, _, _) = run_ed(0x6A, &[], |cpu| {
        cpu.hl = 0x8000;
    });
    assert_eq!(cpu.hl, 0x0000);
    assert_eq!(value(&cpu, "F"), 0x45);

    let (cpu, _, _) = run_ed(0x42, &[], |cpu| {
        cpu.hl = 0x0000;
        cpu.bc = 0x0001;
    });
    assert_eq!(cpu.hl, 0xFFFF);
    assert_eq!(value(&cpu, "F"), 0x93);

    let (cpu, _, _) = run_ed(0x62, &[], |cpu| {
        cpu.hl = 0x1234;
    });
    assert_eq!(cpu.hl, 0x0000);
    assert_eq!(value(&cpu, "F"), 0x42);

    let (cpu, _, _) = run_ed(0x52, &[], |cpu| {
        cpu.hl = 0x1000;
        cpu.de = 0x0001;
        cpu.af = 0x0028;
    });
    assert_eq!(cpu.hl, 0x0FFF);
    assert_eq!(value(&cpu, "F"), 0x3A);

    let (cpu, _, _) = run_ed(0x7A, &[], |cpu| {
        cpu.hl = 0x0001;
        cpu.sp = 0x0001;
        cpu.af = 0x0001;
    });
    assert_eq!(cpu.hl, 0x0003);
    assert_eq!(value(&cpu, "F"), 0x00);

    let (cpu, _, _) = run_ed(0x72, &[], |cpu| {
        cpu.hl = 0x0001;
        cpu.sp = 0x0001;
    });
    assert_eq!(cpu.hl, 0x0000);
    assert_eq!(value(&cpu, "F"), 0x42);
}

#[test]
fn ed_63_and_ed_6b_use_the_ed_timing() {
    let (cpu, bus, cycles) = run_ed(0x63, &[0x00, 0x01], |cpu| cpu.hl = 0xBEEF);
    assert_eq!(cycles, 20);
    assert_eq!(cpu.pc, 4);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(cpu.hl, 0xBEEF);
    assert_eq!(bus.borrow_mut().read(0x0100), 0xEF);
    assert_eq!(bus.borrow_mut().read(0x0101), 0xBE);

    let (cpu, _, cycles) = run_ed(0x6B, &[0x00, 0x01], |cpu| {
        cpu.write_byte(0x0100, 0x34);
        cpu.write_byte(0x0101, 0x12);
    });
    assert_eq!(cycles, 20);
    assert_eq!(cpu.hl, 0x1234);

    let (cpu, bus, _) = run_ed(0x43, &[0x10, 0x01], |cpu| cpu.bc = 0x1122);
    assert_eq!(bus.borrow_mut().read(0x0110), 0x22);
    assert_eq!(bus.borrow_mut().read(0x0111), 0x11);
    assert_eq!(cpu.bc, 0x1122);

    let (cpu, bus, _) = run_ed(0x73, &[0x20, 0x01], |cpu| cpu.sp = 0x3344);
    assert_eq!(bus.borrow_mut().read(0x0120), 0x44);
    assert_eq!(bus.borrow_mut().read(0x0121), 0x33);
    assert_eq!(cpu.sp, 0x3344);

    let (cpu, _, _) = run_ed(0x4B, &[0x00, 0x01], |cpu| {
        cpu.write_byte(0x0100, 0x78);
        cpu.write_byte(0x0101, 0x56);
    });
    assert_eq!(cpu.bc, 0x5678);

    let (cpu, _, _) = run_ed(0x5B, &[0x00, 0x01], |cpu| {
        cpu.write_byte(0x0100, 0x02);
        cpu.write_byte(0x0101, 0x01);
    });
    assert_eq!(cpu.de, 0x0102);

    let (cpu, _, _) = run_ed(0x7B, &[0x00, 0x01], |cpu| {
        cpu.write_byte(0x0100, 0xFE);
        cpu.write_byte(0x0101, 0x02);
    });
    assert_eq!(cpu.sp, 0x02FE);
}

#[test]
fn ed_neg_returns_im_and_interrupt_registers() {
    let (cpu, _, cycles) = run_ed(0x44, &[], |cpu| {
        cpu.af = 0x0128;
    });
    assert_eq!(cycles, 8);
    assert_eq!(value(&cpu, "A"), 0xFF);
    assert_eq!(value(&cpu, "F"), 0xBB);

    let (cpu, _, _) = run_ed(0x44, &[], |cpu| cpu.af = 0x8000);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "F"), 0x87);

    let (cpu, _, cycles) = run_ed(0x45, &[], |cpu| {
        cpu.sp = 0x0100;
        cpu.iff1 = false;
        cpu.iff2 = true;
        cpu.write_byte(0x0100, 0x34);
        cpu.write_byte(0x0101, 0x12);
    });
    assert_eq!(cycles, 14);
    assert_eq!(cpu.pc, 0x1234);
    assert_eq!(cpu.sp, 0x0102);
    assert!(cpu.iff1);
    assert!(cpu.iff2);

    let (cpu, _, _) = run_ed(0x4D, &[], |cpu| {
        cpu.sp = 0x0100;
        cpu.iff1 = true;
        cpu.iff2 = false;
        cpu.write_byte(0x0100, 0x00);
        cpu.write_byte(0x0101, 0x02);
    });
    assert_eq!(cpu.pc, 0x0200);
    assert!(!cpu.iff1);

    for (opcode, im) in [(0x46u8, 0u8), (0x56, 1), (0x5E, 2)] {
        let (cpu, _, cycles) = run_ed(opcode, &[], |_| {});
        assert_eq!(cycles, 8, "{opcode:#04x}");
        assert_eq!(value(&cpu, "IM"), u16::from(im), "{opcode:#04x}");
    }

    let (cpu, _, cycles) = run_ed(0x47, &[], |cpu| {
        cpu.af = 0x3CFF;
    });
    assert_eq!(cycles, 9);
    assert_eq!(value(&cpu, "I"), 0x3C);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(value(&cpu, "F"), 0xFF);

    let (cpu, _, _) = run_ed(0x4F, &[], |cpu| cpu.af = 0x8000);
    assert_eq!(value(&cpu, "R"), 0x80);

    let (cpu, _, cycles) = run_ed(0x57, &[], |cpu| {
        cpu.i = 0x80;
        cpu.iff2 = true;
        cpu.af = 0x0029;
    });
    assert_eq!(cycles, 9);
    assert_eq!(value(&cpu, "A"), 0x80);
    assert_eq!(value(&cpu, "F"), 0x85);

    let (cpu, _, _) = run_ed(0x5F, &[], |cpu| {
        cpu.r = 0x7E;
        cpu.iff2 = true;
    });
    assert_eq!(value(&cpu, "A"), 0x00);
    assert_eq!(value(&cpu, "F"), 0x44);
    assert_eq!(value(&cpu, "R"), 0x00);
}

#[test]
fn rld_and_rrd_rotate_the_low_nibble() {
    let (cpu, bus, cycles) = run_ed(0x6F, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.af = 0x1201;
        cpu.write_byte(0x0200, 0x34);
    });
    assert_eq!(cycles, 18);
    assert_eq!(value(&cpu, "A"), 0x13);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x42);
    assert_eq!(value(&cpu, "F"), 0x01);

    let (cpu, bus, _) = run_ed(0x67, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.af = 0x1201;
        cpu.write_byte(0x0200, 0x34);
    });
    assert_eq!(value(&cpu, "A"), 0x14);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x23);
    assert_eq!(value(&cpu, "F"), 0x05);
}

#[test]
fn block_transfer_and_compare_repeat_until_done() {
    let (cpu, bus, cycles) = run_ed(0xA0, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.de = 0x0210;
        cpu.bc = 0x0002;
        cpu.af = 0x00FF;
        cpu.write_byte(0x0200, 0x5A);
    });
    assert_eq!(cycles, 16);
    assert_eq!(cpu.pc, 2);
    assert_eq!(bus.borrow_mut().read(0x0210), 0x5A);
    assert_eq!(cpu.hl, 0x0201);
    assert_eq!(cpu.de, 0x0211);
    assert_eq!(cpu.bc, 0x0001);
    assert_eq!(value(&cpu, "F"), 0xED);

    let (cpu, _, cycles) = run_ed(0xB0, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.de = 0x0210;
        cpu.bc = 0x0002;
        cpu.af = 0x00FF;
        cpu.write_byte(0x0200, 0x5A);
    });
    assert_eq!(cycles, 21);
    assert_eq!(cpu.pc, 0);
    assert_eq!(cpu.bc, 0x0001);
    assert_eq!(value(&cpu, "F"), 0xED);

    let (cpu, _, cycles) = run_ed(0xB0, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.de = 0x0210;
        cpu.bc = 0x0001;
        cpu.af = 0x00FF;
    });
    assert_eq!(cycles, 16);
    assert_eq!(cpu.pc, 2);
    assert_eq!(cpu.bc, 0x0000);
    assert_eq!(value(&cpu, "F"), 0xE9);

    let (cpu, bus, _) = run_ed(0xA8, &[], |cpu| {
        cpu.hl = 0x0201;
        cpu.de = 0x0211;
        cpu.bc = 0x0001;
        cpu.write_byte(0x0201, 0x5A);
    });
    assert_eq!(cpu.hl, 0x0200);
    assert_eq!(cpu.de, 0x0210);
    assert_eq!(bus.borrow_mut().read(0x0211), 0x5A);
    assert_eq!(value(&cpu, "F"), 0x00);

    let (cpu, _, cycles) = run_ed(0xA1, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.bc = 0x0002;
        cpu.af = 0x1029;
        cpu.write_byte(0x0200, 0x01);
    });
    assert_eq!(cycles, 16);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(cpu.hl, 0x0201);
    assert_eq!(cpu.bc, 0x0001);
    assert_eq!(value(&cpu, "F"), 0x3F);

    let (cpu, _, cycles) = run_ed(0xB1, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.bc = 0x0003;
        cpu.af = 0x2200;
        cpu.write_byte(0x0200, 0x22);
    });
    assert_eq!(cycles, 16);
    assert_eq!(cpu.pc, 2);
    assert_eq!(cpu.bc, 0x0002);
    assert_eq!(value(&cpu, "F"), 0x46);

    let (cpu, _, cycles) = run_ed(0xB1, &[], |cpu| {
        cpu.hl = 0x0200;
        cpu.bc = 0x0002;
        cpu.af = 0x0100;
        cpu.write_byte(0x0200, 0x02);
    });
    assert_eq!(cycles, 21);
    assert_eq!(cpu.pc, 0);
    assert_eq!(cpu.bc, 0x0001);
    assert_eq!(value(&cpu, "F"), 0x96);

    let (cpu, _, _) = run_ed(0xA9, &[], |cpu| {
        cpu.hl = 0x0201;
        cpu.bc = 0x0001;
        cpu.af = 0x2200;
        cpu.write_byte(0x0201, 0x22);
    });
    assert_eq!(cpu.hl, 0x0200);
    assert_eq!(value(&cpu, "F"), 0x42);
}

#[test]
fn block_io_decrements_b_and_repeats_while_b_remains() {
    let reads = Rc::new(RefCell::new(Vec::new()));
    let (cpu, bus, cycles) = run_ed(0xA2, &[], {
        let reads = Rc::clone(&reads);
        move |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0200;
            cpu.af = 0x00FF;
            plant_port(cpu, 0x77, reads, Rc::new(RefCell::new(Vec::new())));
        }
    });
    assert_eq!(cycles, 16);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x77);
    assert_eq!(cpu.bc, 0x0130);
    assert_eq!(cpu.hl, 0x0201);
    assert_eq!(value(&cpu, "F"), 0xBF);
    assert_eq!(reads.borrow().as_slice(), &[0x0230]);

    let (cpu, _, cycles) = run_ed(0xB2, &[], |cpu| {
        cpu.bc = 0x0130;
        cpu.hl = 0x0200;
        attach_logged_port(&cpu.bus(), 0x01);
    });
    assert_eq!(cycles, 16);
    assert_eq!(cpu.pc, 2);
    assert_eq!(cpu.bc, 0x0030);
    assert_eq!(value(&cpu, "F"), 0x42);

    let (cpu, _, cycles) = run_ed(0xB2, &[], |cpu| {
        cpu.bc = 0x0230;
        cpu.hl = 0x0200;
        attach_logged_port(&cpu.bus(), 0x01);
    });
    assert_eq!(cycles, 21);
    assert_eq!(cpu.pc, 0);
    assert_eq!(cpu.bc, 0x0130);
    assert_eq!(value(&cpu, "F"), 0x02);

    let (cpu, bus, _) = run_ed(0xAA, &[], |cpu| {
        cpu.bc = 0x0230;
        cpu.hl = 0x0201;
        attach_logged_port(&cpu.bus(), 0x77);
    });
    assert_eq!(cpu.hl, 0x0200);
    assert_eq!(cpu.bc, 0x0130);
    assert_eq!(bus.borrow_mut().read(0x0201), 0x77);

    let writes = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0xA3, &[], {
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0200;
            cpu.af = 0x0000;
            cpu.write_byte(0x0200, 0x55);
            plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
        }
    });
    assert_eq!(cycles, 16);
    assert_eq!(cpu.bc, 0x0130);
    assert_eq!(cpu.hl, 0x0201);
    assert_eq!(value(&cpu, "F"), 0x02);
    assert_eq!(writes.borrow().as_slice(), &[(0x0130, 0x55)]);

    let writes = Rc::new(RefCell::new(Vec::new()));
    let (_, _, _) = run_ed(0xA3, &[], {
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x0130;
            cpu.hl = 0x0200;
            cpu.write_byte(0x0200, 0x55);
            plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
        }
    });
    assert_eq!(writes.borrow().as_slice(), &[(0x0030, 0x55)]);

    let (cpu, _, cycles) = run_ed(0xB3, &[], |cpu| {
        cpu.bc = 0x0230;
        cpu.hl = 0x0200;
        cpu.write_byte(0x0200, 0x55);
        attach_logged_port(&cpu.bus(), 0);
    });
    assert_eq!(cycles, 21);
    assert_eq!(cpu.pc, 0);
    assert_eq!(cpu.bc, 0x0130);

    let writes = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, _) = run_ed(0xAB, &[], {
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x0230;
            cpu.hl = 0x0201;
            cpu.write_byte(0x0201, 0x55);
            plant_port(cpu, 0, Rc::new(RefCell::new(Vec::new())), writes);
        }
    });
    assert_eq!(cpu.hl, 0x0200);
    assert_eq!(writes.borrow().as_slice(), &[(0x0130, 0x55)]);
}

#[test]
fn ed_duplicates_repeat_neg_ret_and_im() {
    for opcode in [0x44u8, 0x4C, 0x54, 0x5C, 0x64, 0x6C, 0x74, 0x7C] {
        let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| cpu.af = 0x0128);
        assert_eq!(cycles, 8, "{opcode:#04x}");
        assert_eq!(value(&cpu, "A"), 0xFF, "{opcode:#04x}");
        assert_eq!(value(&cpu, "F"), 0xBB, "{opcode:#04x}");
    }

    for opcode in [0x45u8, 0x55, 0x65, 0x75, 0x4D, 0x5D, 0x6D, 0x7D] {
        let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| {
            cpu.sp = 0x0100;
            cpu.iff1 = false;
            cpu.iff2 = true;
            cpu.write_byte(0x0100, 0x34);
            cpu.write_byte(0x0101, 0x12);
        });
        assert_eq!(cycles, 14, "{opcode:#04x}");
        assert_eq!(cpu.pc, 0x1234, "{opcode:#04x}");
        assert!(cpu.iff1, "{opcode:#04x}");
    }

    for (opcode, im) in [
        (0x46u8, 0u8),
        (0x4E, 0),
        (0x66, 0),
        (0x6E, 0),
        (0x56, 1),
        (0x76, 1),
        (0x5E, 2),
        (0x7E, 2),
    ] {
        let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| cpu.im = if im == 2 { 0 } else { 2 });
        assert_eq!(cycles, 8, "{opcode:#04x}");
        assert_eq!(cpu.im, im, "{opcode:#04x}");
    }
}

#[test]
fn ed_70_reads_the_port_and_ed_71_writes_zero() {
    let reads = Rc::new(RefCell::new(Vec::new()));
    let writes = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0x70, &[], {
        let reads = Rc::clone(&reads);
        let writes = Rc::clone(&writes);
        move |cpu| {
            cpu.bc = 0x1234;
            cpu.af = 0x1129;
            plant_port(cpu, 0x80, reads, writes);
        }
    });
    assert_eq!(cycles, 12);
    assert_eq!(value(&cpu, "A"), 0x11);
    assert_eq!(cpu.bc, 0x1234);
    assert_eq!(value(&cpu, "F"), 0x81);
    assert_eq!(reads.borrow().as_slice(), &[0x1234]);
    assert!(writes.borrow().is_empty());

    let (cpu, _, _) = run_ed(0x70, &[], |cpu| {
        cpu.bc = 0x0007;
        cpu.af = 0x5500;
        attach_logged_port(&cpu.bus(), 0x00);
    });
    assert_eq!(value(&cpu, "A"), 0x55);
    assert_eq!(cpu.bc, 0x0007);
    assert_eq!(value(&cpu, "F"), 0x44);

    let writes = Rc::new(RefCell::new(Vec::new()));
    let reads = Rc::new(RefCell::new(Vec::new()));
    let (cpu, _, cycles) = run_ed(0x71, &[], {
        let writes = Rc::clone(&writes);
        let reads = Rc::clone(&reads);
        move |cpu| {
            cpu.bc = 0x1234;
            cpu.af = 0xFFFF;
            plant_port(cpu, 0xFF, reads, writes);
        }
    });
    assert_eq!(cycles, 12);
    assert_eq!(cpu.af, 0xFFFF);
    assert_eq!(cpu.bc, 0x1234);
    assert_eq!(writes.borrow().as_slice(), &[(0x1234, 0x00)]);
    assert!(reads.borrow().is_empty());
}

#[test]
fn an_ed_byte_outside_the_table_is_an_eight_cycle_nop() {
    for opcode in [0x00u8, 0x3F, 0x77, 0x7F, 0x80, 0x9F, 0xC0, 0xFF] {
        let (cpu, _, cycles) = run_ed(opcode, &[], |cpu| {
            cpu.af = 0x1234;
            cpu.bc = 0x5678;
            cpu.hl = 0x9ABC;
            cpu.im = 2;
        });
        assert_eq!(cycles, 8, "{opcode:#04x}");
        assert_eq!(cpu.pc, 2, "{opcode:#04x}");
        assert_eq!(value(&cpu, "R"), 2, "{opcode:#04x}");
        assert_eq!(cpu.af, 0x1234, "{opcode:#04x}");
        assert_eq!(cpu.bc, 0x5678, "{opcode:#04x}");
        assert_eq!(cpu.hl, 0x9ABC, "{opcode:#04x}");
        assert_eq!(cpu.im, 2, "{opcode:#04x}");
    }
}
