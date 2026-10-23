use super::{step_bytes, value};
use crate::Cpu;

#[test]
fn index_prefixes_replace_hl_and_keep_iy_apart_from_ix() {
    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x21, 0x34, 0x12], |_| {});
    assert_eq!(cycles, 14);
    assert_eq!(cpu.ix, 0x1234);
    assert_eq!(cpu.hl, 0);
    assert_eq!(cpu.pc, 4);
    assert_eq!(value(&cpu, "R"), 2);

    let (cpu, _, cycles) = step_bytes(&[0xFD, 0x21, 0x78, 0x56], |cpu| cpu.ix = 0x1111);
    assert_eq!(cycles, 14);
    assert_eq!(cpu.iy, 0x5678);
    assert_eq!(cpu.ix, 0x1111);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x22, 0x00, 0x01], |cpu| cpu.ix = 0xBEEF);
    assert_eq!(cycles, 20);
    assert_eq!(bus.borrow_mut().read(0x0100), 0xEF);
    assert_eq!(bus.borrow_mut().read(0x0101), 0xBE);
    assert_eq!(cpu.ix, 0xBEEF);

    let (cpu, _, cycles) = step_bytes(&[0xFD, 0x2A, 0x00, 0x01], |cpu| {
        cpu.write_byte(0x0100, 0x34);
        cpu.write_byte(0x0101, 0x12);
    });
    assert_eq!(cycles, 20);
    assert_eq!(cpu.iy, 0x1234);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x23], |cpu| {
        cpu.ix = 0x00FF;
        cpu.af = 0x00FF;
    });
    assert_eq!(cycles, 10);
    assert_eq!(cpu.ix, 0x0100);
    assert_eq!(value(&cpu, "F"), 0xFF);

    let (cpu, _, _) = step_bytes(&[0xDD, 0x2B], |cpu| cpu.ix = 0x0100);
    assert_eq!(cpu.ix, 0x00FF);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x09], |cpu| {
        cpu.ix = 0x0FFF;
        cpu.bc = 0x0001;
        cpu.af = 0x00EC;
    });
    assert_eq!(cycles, 15);
    assert_eq!(cpu.ix, 0x1000);
    assert_eq!(value(&cpu, "F"), 0xFC);
    assert_eq!(cpu.hl, 0);

    let (cpu, _, _) = step_bytes(&[0xFD, 0x29], |cpu| {
        cpu.iy = 0x8000;
        cpu.af = 0x0028;
    });
    assert_eq!(cpu.iy, 0);
    assert_eq!(value(&cpu, "F"), 0x29);

    let (cpu, _, _) = step_bytes(&[0xDD, 0x39], |cpu| {
        cpu.ix = 0x0010;
        cpu.sp = 0x0020;
        cpu.af = 0x00FF;
    });
    assert_eq!(cpu.ix, 0x0030);
    assert_eq!(value(&cpu, "F"), 0xEC);
}

#[test]
fn index_halves_and_displacements_use_the_named_register() {
    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x24], |cpu| {
        cpu.ix = 0x7F00;
        cpu.hl = 0x1111;
        cpu.af = 0x0029;
    });
    assert_eq!(cycles, 8);
    assert_eq!(cpu.ix, 0x8000);
    assert_eq!(cpu.hl, 0x1111);
    assert_eq!(value(&cpu, "F"), 0x95);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x2E, 0x5A], |cpu| cpu.ix = 0x1200);
    assert_eq!(cycles, 11);
    assert_eq!(cpu.ix, 0x125A);
    assert_eq!(value(&cpu, "R"), 2);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x44], |cpu| {
        cpu.ix = 0xAB00;
        cpu.bc = 0x0000;
    });
    assert_eq!(cycles, 8);
    assert_eq!(cpu.bc, 0xAB00);
    assert_eq!(cpu.ix, 0xAB00);

    let (cpu, _, cycles) = step_bytes(&[0xFD, 0x6E, 0x00], |cpu| {
        cpu.iy = 0x0200;
        cpu.hl = 0x2200;
        cpu.write_byte(0x0200, 0x11);
    });
    assert_eq!(cycles, 19);
    assert_eq!(cpu.hl, 0x2211);
    assert_eq!(cpu.iy, 0x0200);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x77, 0x05], |cpu| {
        cpu.ix = 0x0200;
        cpu.hl = 0x00AA;
        cpu.af = 0x5A00;
    });
    assert_eq!(cycles, 19);
    assert_eq!(bus.borrow_mut().read(0x0205), 0x5A);
    assert_eq!(cpu.hl, 0x00AA);
    assert_eq!(cpu.ix, 0x0200);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x7E, 0xFE], |cpu| {
        cpu.ix = 0x0210;
        cpu.write_byte(0x020E, 0x42);
    });
    assert_eq!(cycles, 19);
    assert_eq!(value(&cpu, "A"), 0x42);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x86, 0x01], |cpu| {
        cpu.ix = 0x0200;
        cpu.af = 0x1000;
        cpu.write_byte(0x0201, 0x01);
    });
    assert_eq!(cycles, 19);
    assert_eq!(value(&cpu, "A"), 0x11);
    assert_eq!(value(&cpu, "F"), 0x00);

    let (cpu, _, _) = step_bytes(&[0xFD, 0x84], |cpu| {
        cpu.iy = 0x0300;
        cpu.af = 0x1000;
    });
    assert_eq!(value(&cpu, "A"), 0x13);
    assert_eq!(cpu.hl, 0);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x34, 0x02], |cpu| {
        cpu.ix = 0x0200;
        cpu.af = 0x0029;
        cpu.write_byte(0x0202, 0x7F);
    });
    assert_eq!(cycles, 23);
    assert_eq!(bus.borrow_mut().read(0x0202), 0x80);
    assert_eq!(value(&cpu, "F"), 0x95);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0x36, 0x03, 0x99], |cpu| cpu.ix = 0x0200);
    assert_eq!(cycles, 19);
    assert_eq!(bus.borrow_mut().read(0x0203), 0x99);
    assert_eq!(cpu.pc, 4);
}

#[test]
fn index_stack_jumps_and_prefix_fallthrough() {
    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xE5], |cpu| {
        cpu.ix = 0xBEEF;
        cpu.sp = 0x0300;
    });
    assert_eq!(cycles, 15);
    assert_eq!(cpu.sp, 0x02FE);
    assert_eq!(bus.borrow_mut().read(0x02FE), 0xEF);
    assert_eq!(bus.borrow_mut().read(0x02FF), 0xBE);

    let (cpu, _, cycles) = step_bytes(&[0xFD, 0xE1], |cpu| {
        cpu.sp = 0x0300;
        cpu.write_byte(0x0300, 0x34);
        cpu.write_byte(0x0301, 0x12);
    });
    assert_eq!(cycles, 14);
    assert_eq!(cpu.iy, 0x1234);
    assert_eq!(cpu.hl, 0);
    assert_eq!(cpu.sp, 0x0302);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0xE9], |cpu| cpu.ix = 0x0200);
    assert_eq!(cycles, 8);
    assert_eq!(cpu.pc, 0x0200);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0xF9], |cpu| cpu.ix = 0x1234);
    assert_eq!(cycles, 10);
    assert_eq!(cpu.sp, 0x1234);
    assert_eq!(cpu.hl, 0);

    let (cpu, _, _) = step_bytes(&[0xDD, 0xEB], |cpu| {
        cpu.ix = 0x1111;
        cpu.de = 0x2222;
    });
    assert_eq!(cpu.ix, 0x2222);
    assert_eq!(cpu.de, 0x1111);
    assert_eq!(cpu.hl, 0);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xE3], |cpu| {
        cpu.ix = 0x1111;
        cpu.sp = 0x0300;
        cpu.write_byte(0x0300, 0x22);
        cpu.write_byte(0x0301, 0x33);
    });
    assert_eq!(cycles, 23);
    assert_eq!(cpu.ix, 0x3322);
    assert_eq!(cpu.sp, 0x0300);
    assert_eq!(bus.borrow_mut().read(0x0300), 0x11);
    assert_eq!(bus.borrow_mut().read(0x0301), 0x11);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x00], |cpu| {
        cpu.ix = 0x1234;
        cpu.hl = 0x5678;
    });
    assert_eq!(cycles, 8);
    assert_eq!(cpu.pc, 2);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(cpu.ix, 0x1234);
    assert_eq!(cpu.hl, 0x5678);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x01, 0x34, 0x12], |_| {});
    assert_eq!(cycles, 14);
    assert_eq!(cpu.bc, 0x1234);
    assert_eq!(cpu.ix, 0);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0xED, 0x44], |cpu| {
        cpu.af = 0x0100;
        cpu.ix = 0x2222;
    });
    assert_eq!(cycles, 12);
    assert_eq!(value(&cpu, "A"), 0xFF);
    assert_eq!(cpu.ix, 0x2222);
    assert_eq!(value(&cpu, "R"), 3);

    let (cpu, _, cycles) = step_bytes(&[0xDD, 0x76], |_| {});
    assert_eq!(cycles, 8);
    assert!(cpu.halted());
    assert_eq!(cpu.pc, 2);

    let (mut cpu, _, cycles) = step_bytes(&[0xDD, 0xFD, 0x23], |cpu| {
        cpu.ix = 0x1000;
        cpu.iy = 0x0010;
    });
    assert_eq!(cycles, 4);
    assert_eq!(cpu.pc, 1);
    assert_eq!(value(&cpu, "R"), 1);
    assert_eq!(cpu.ix, 0x1000);
    assert_eq!(cpu.iy, 0x0010);
    let cycles = cpu.step();
    assert_eq!(cycles, 10);
    assert_eq!(cpu.pc, 3);
    assert_eq!(value(&cpu, "R"), 3);
    assert_eq!(cpu.ix, 0x1000);
    assert_eq!(cpu.iy, 0x0011);
}

#[test]
fn indexed_cb_writes_memory_and_the_named_register() {
    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xCB, 0x01, 0x06], |cpu| {
        cpu.ix = 0x0200;
        cpu.af = 0x0028;
        cpu.write_byte(0x0201, 0x81);
    });
    assert_eq!(cycles, 23);
    assert_eq!(bus.borrow_mut().read(0x0201), 0x03);
    assert_eq!(value(&cpu, "F"), 0x05);
    assert_eq!(value(&cpu, "R"), 3);
    assert_eq!(cpu.bc, 0);

    let (cpu, bus, cycles) = step_bytes(&[0xFD, 0xCB, 0x00, 0x00], |cpu| {
        cpu.iy = 0x0200;
        cpu.af = 0x0028;
        cpu.write_byte(0x0200, 0x81);
    });
    assert_eq!(cycles, 23);
    assert_eq!(bus.borrow_mut().read(0x0200), 0x03);
    assert_eq!(cpu.bc, 0x0300);
    assert_eq!(cpu.hl, 0);

    let (cpu, bus, cycles) = step_bytes(&[0xDD, 0xCB, 0x02, 0x46], |cpu| {
        cpu.ix = 0x0200;
        cpu.af = 0x0001;
        cpu.wz = 0x2800;
        cpu.write_byte(0x0202, 0x01);
    });
    assert_eq!(cycles, 20);
    assert_eq!(value(&cpu, "F"), 0x11);
    assert_eq!(bus.borrow_mut().read(0x0202), 0x01);
    assert_eq!(cpu.bc, 0);
    assert_eq!(cpu.wz, 0x0202);

    let (cpu, bus, _) = step_bytes(&[0xDD, 0xCB, 0x00, 0xC5], |cpu| {
        cpu.ix = 0x0200;
        cpu.af = 0x00FF;
        cpu.write_byte(0x0200, 0x00);
    });
    assert_eq!(bus.borrow_mut().read(0x0200), 0x01);
    assert_eq!(cpu.hl, 0x0001);
    assert_eq!(value(&cpu, "F"), 0xFF);
}
