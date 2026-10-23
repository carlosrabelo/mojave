use super::{step_bytes, value};
use crate::Cpu;

#[test]
fn ei_enables_interrupts_after_the_following_instruction() {
    let (mut cpu, bus, cycles) = step_bytes(&[0xFB, 0x3C, 0x00], |cpu| {
        cpu.af = 0x1000;
        cpu.im = 1;
        cpu.sp = 0x0300;
        cpu.set_int(true);
    });
    assert_eq!(cycles, 4);
    assert!(!cpu.iff1);
    assert!(!cpu.iff2);

    let cycles = cpu.step();
    assert_eq!(cycles, 4);
    assert_eq!(value(&cpu, "A"), 0x11);
    assert!(cpu.iff1);
    assert!(cpu.iff2);
    assert_eq!(cpu.pc, 2);

    let cycles = cpu.step();
    assert_eq!(cycles, 13);
    assert_eq!(cpu.pc, 0x0038);
    assert!(!cpu.iff1);
    assert!(!cpu.iff2);
    assert_eq!(cpu.sp, 0x02FE);
    assert_eq!(bus.borrow_mut().read(0x02FE), 0x02);
    assert_eq!(bus.borrow_mut().read(0x02FF), 0x00);

    let (mut cpu, _, cycles) = step_bytes(&[0xFB, 0xF3, 0x00], |cpu| {
        cpu.set_int(true);
        cpu.im = 1;
    });
    assert_eq!(cycles, 4);
    let cycles = cpu.step();
    assert_eq!(cycles, 4);
    assert!(!cpu.iff1);
    let cycles = cpu.step();
    assert_eq!(cycles, 4);
    assert_eq!(cpu.pc, 3);
}

#[test]
fn nmi_during_halt_pushes_the_instruction_after_halt() {
    let (mut cpu, bus, cycles) = step_bytes(&[0x76, 0x3C], |cpu| {
        cpu.iff1 = true;
        cpu.iff2 = true;
        cpu.sp = 0x0300;
        cpu.write_byte(0x0066, 0x00);
    });
    assert_eq!(cycles, 4);
    assert!(cpu.halted());
    assert_eq!(cpu.pc, 1);

    cpu.set_nmi(true);
    let cycles = cpu.step();
    assert_eq!(cycles, 11);
    assert!(!cpu.halted());
    assert_eq!(cpu.pc, 0x0066);
    assert!(!cpu.iff1);
    assert!(cpu.iff2);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(bus.borrow_mut().read(0x02FE), 0x01);
    assert_eq!(bus.borrow_mut().read(0x02FF), 0x00);

    let cycles = cpu.step();
    assert_eq!(cycles, 4);
    assert_eq!(cpu.pc, 0x0067);

    cpu.set_nmi(false);
    cpu.set_nmi(true);
    let cycles = cpu.step();
    assert_eq!(cycles, 11);
    assert_eq!(cpu.pc, 0x0066);
    assert_eq!(cpu.sp, 0x02FC);
    assert_eq!(bus.borrow_mut().read(0x02FC), 0x67);
}

#[test]
fn maskable_interrupts_follow_the_mode_and_yield_to_nmi() {
    let (cpu, bus, cycles) = step_bytes(&[0x3C], |cpu| {
        cpu.af = 0x1000;
        cpu.iff1 = true;
        cpu.iff2 = true;
        cpu.im = 1;
        cpu.sp = 0x0300;
        cpu.set_int(true);
    });
    assert_eq!(cycles, 13);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(cpu.pc, 0x0038);
    assert_eq!(bus.borrow_mut().read(0x02FE), 0x00);
    assert!(!cpu.iff1);

    let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
        cpu.iff1 = true;
        cpu.im = 0;
        cpu.sp = 0x0300;
        cpu.set_data_bus(0xFF);
        cpu.set_int(true);
    });
    assert_eq!(cycles, 11);
    assert_eq!(cpu.pc, 0x0038);

    let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
        cpu.af = 0x1000;
        cpu.iff1 = true;
        cpu.im = 0;
        cpu.set_data_bus(0x3C);
        cpu.set_int(true);
    });
    assert_eq!(cycles, 4);
    assert_eq!(value(&cpu, "A"), 0x11);
    assert_eq!(cpu.pc, 0);

    let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
        cpu.iff1 = true;
        cpu.im = 2;
        cpu.i = 0x01;
        cpu.sp = 0x0300;
        cpu.set_data_bus(0x80);
        cpu.write_byte(0x0180, 0x34);
        cpu.write_byte(0x0181, 0x12);
        cpu.set_int(true);
    });
    assert_eq!(cycles, 19);
    assert_eq!(cpu.pc, 0x1234);
    assert!(!cpu.iff2);

    let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
        cpu.iff1 = true;
        cpu.im = 1;
        cpu.set_int(true);
        cpu.set_nmi(true);
    });
    assert_eq!(cycles, 11);
    assert_eq!(cpu.pc, 0x0066);

    let (cpu, _, cycles) = step_bytes(&[0x00], |cpu| {
        cpu.im = 1;
        cpu.set_int(true);
    });
    assert_eq!(cycles, 4);
    assert_eq!(cpu.pc, 1);
}
