//! MSX1. Z80, four primary slots, and the PPI.

use crate::devices::msx1::{CLOCK_HZ, FRAME_HZ, Map, PpiPort, SCREEN_HEIGHT, SCREEN_WIDTH};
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
    use crate::devices::msx1::CLOCK_HZ;

    #[test]
    fn clock_is_3579545_and_reset_sees_slot_zero() {
        let built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert_eq!(built.frame_hz(), 60);
        assert_eq!(built.screen_size(), Some((256, 192)));
        // Empty BIOS reads as 0xFF until a load fills it.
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
        // Page 1 → slot 1.
        bus.borrow_mut().write_port(0xA8, 0x04);
        assert_eq!(bus.borrow_mut().read(0x4020), 0x77);
    }
}
