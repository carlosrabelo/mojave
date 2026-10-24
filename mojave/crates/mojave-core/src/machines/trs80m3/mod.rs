//! TRS-80 Model III. 14 KiB of ROM with a latch window, and 48 KiB of RAM.

use crate::{Cpu, Machine, Memory, Z80};

/// Model III machine. ROM ignores guest writes. RAM covers `0x4000` through the end.
///
/// The ROM image is 14 KiB. Addresses `0x37E0`–`0x37F0` are the latch window: a
/// `load` writes those bytes under the window, and an unused offset reads them.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(2_027_520);
    machine
        .attach_device(0x0000, 0x3800, Memory::new(0x3800, true))
        .expect("rom");
    machine
        .attach_device(0x4000, 0, Memory::new(0xC000, false))
        .expect("ram");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;

    #[test]
    fn rom_keeps_a_loaded_byte_and_ram_holds_forty_eight_kib() {
        let built = machine();
        assert!(built.screen().is_none());
        let bus = built.bus();
        bus.borrow_mut().load(0x0000, &[0xC3]);
        bus.borrow_mut().write(0x0000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xC3);
        bus.borrow_mut().write(0x37DF, 0x55);
        assert_eq!(bus.borrow_mut().read(0x37DF), 0);
        bus.borrow_mut().load(0x37DF, &[0xAA]);
        assert_eq!(bus.borrow_mut().read(0x37DF), 0xAA);
        let mut image = vec![0; 0x3800];
        image[0x37E2] = 0x5A;
        image[0x37FF] = 0xA5;
        bus.borrow_mut().load(0x0000, &image);
        assert_eq!(bus.borrow_mut().read(0x37E2), 0x5A);
        bus.borrow_mut().write(0x37E2, 0x00);
        assert_eq!(bus.borrow_mut().read(0x37E2), 0x5A);
        assert_eq!(bus.borrow_mut().read(0x37FF), 0xA5);
        bus.borrow_mut().write(0x37FF, 0x00);
        assert_eq!(bus.borrow_mut().read(0x37FF), 0xA5);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        bus.borrow_mut().write(0xFFFF, 0x42);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0x42);
        assert_eq!(bus.borrow_mut().read(0x3800), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3C00), 0xFF);
    }
}
