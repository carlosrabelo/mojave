//! MSX1. Z80, four primary slots, PPI, TMS9918A, and AY-3-8910.

use std::rc::Rc;

use crate::devices::msx1::{
    AyPort, CLOCK_HZ, FRAME_HZ, Map, MsxVideo, PpiPort, SCREEN_HEIGHT, SCREEN_WIDTH, VdpPort,
};
use crate::{Cpu, Machine, Z80};

/// MSX1 with an empty cartridge slot and an empty BIOS.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let map = Map::new();
    let state = map.state();
    machine.set_cartridge(map.cartridge());
    machine.set_video(MsxVideo::new(Rc::clone(&state)));
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x0098, 0x009A, true, VdpPort::new(Rc::clone(&state)))
        .expect("vdp");
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00A0, 0x00A3, true, AyPort::new(Rc::clone(&state)))
        .expect("ay");
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00A8, 0x00AC, true, PpiPort::new(state))
        .expect("ppi");
    machine.attach_device(0x0000, 0, map).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::ScreenRegistry;
    use crate::devices::msx1::{CLOCK_HZ, SCREEN_HEIGHT, SCREEN_WIDTH};

    #[test]
    fn clock_is_3579545_and_reset_sees_slot_zero() {
        let built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert_eq!(built.frame_hz(), 60);
        assert_eq!(built.screen_size(), Some((256, 192)));
        assert_eq!(built.bus().borrow_mut().read(0x0000), 0xFF);
    }

    #[test]
    fn ppi_port_a_pages_a_cartridge_byte() {
        let built = machine();
        let mut image = vec![0x00; 0x4000];
        image[0] = 0x41;
        image[1] = 0x42;
        image[0x20] = 0x77;
        built.cartridge().unwrap().attach(image);
        let bus = built.bus();
        bus.borrow_mut().write_port(0xAB, 0x82);
        bus.borrow_mut().write_port(0xA8, 0x04);
        assert_eq!(bus.borrow_mut().read(0x4020), 0x77);
    }

    #[test]
    fn a_vdp_register_write_changes_the_following_frame() {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), SCREEN_WIDTH, SCREEN_HEIGHT);
        let bus = built.bus();
        // Backdrop colour 7 (cyan) in register 7; blanking off so paint runs.
        bus.borrow_mut().write_port(0x99, 0x07);
        bus.borrow_mut().write_port(0x99, 0x80 | 7);
        bus.borrow_mut().write_port(0x99, 0x40);
        bus.borrow_mut().write_port(0x99, 0x80 | 1);
        built.refresh();
        let screen = built.screen().unwrap();
        let pixel = screen.borrow().get_pixel(0, 0);
        // Colour 7 is non-black in the TMS palette.
        assert_ne!(pixel, 0);
    }

    #[test]
    fn an_ay_period_latches_through_a0_a1() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write_port(0xA0, 0);
        bus.borrow_mut().write_port(0xA1, 0x34);
        bus.borrow_mut().write_port(0xA0, 1);
        bus.borrow_mut().write_port(0xA1, 0x05);
        bus.borrow_mut().write_port(0xA0, 0);
        assert_eq!(built.bus().borrow_mut().read_port(0xA2), 0x34);
    }

    #[test]
    fn vdp_frame_irq_reaches_the_cpu() {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), SCREEN_WIDTH, SCREEN_HEIGHT);
        let bus = built.bus();
        bus.borrow_mut().write_port(0x99, 0x20);
        bus.borrow_mut().write_port(0x99, 0x80 | 1);
        built.refresh();
        built.tick(0);
        assert!(built.cpu().int_line());
        let _ = built.bus().borrow_mut().read_port(0x99);
        built.tick(0);
        assert!(!built.cpu().int_line());
    }
}
