//! Commodore 64. 6510 port, 64 KiB RAM, and banked BASIC/KERNAL/character ROM.

use crate::devices::c64::{CLOCK_HZ, Map};
use crate::{Cpu, M6502, Machine};

/// PAL C64 map. VIC-II, SID, and the CIAs attach in a later task.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6502::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.attach_device(0x0000, 0, Map::new()).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::devices::c64::CLOCK_HZ;

    #[test]
    fn rom_keeps_a_loaded_byte_and_the_port_swaps_basic_for_ram() {
        let built = machine();
        assert!(built.screen().is_none());
        assert!(built.tty().is_none());
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        let bus = built.bus();

        assert_eq!(bus.borrow_mut().read(0x0000), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x0001), 0x37);

        bus.borrow_mut().load(0xA000, &[0xAA, 0xBB]);
        bus.borrow_mut().load(0xE000, &[0xCC]);
        assert_eq!(bus.borrow_mut().read(0xA000), 0xAA);
        assert_eq!(bus.borrow_mut().read(0xA001), 0xBB);
        assert_eq!(bus.borrow_mut().read(0xE000), 0xCC);

        // Write under BASIC while it is mapped.
        bus.borrow_mut().write(0xA000, 0x11);
        assert_eq!(bus.borrow_mut().read(0xA000), 0xAA);

        // Clear LORAM: BASIC window becomes the RAM underneath.
        bus.borrow_mut().write(0x0001, 0x36);
        assert_eq!(bus.borrow_mut().read(0xA000), 0x11);
        assert_eq!(bus.borrow_mut().read(0xE000), 0xCC);

        // Restore BASIC, I/O, KERNAL.
        bus.borrow_mut().write(0x0001, 0x37);
        assert_eq!(bus.borrow_mut().read(0xA000), 0xAA);
    }

    #[test]
    fn always_ram_windows_and_char_rom_follow_the_port() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x0800, 0x42);
        assert_eq!(bus.borrow_mut().read(0x0800), 0x42);
        bus.borrow_mut().write(0xC000, 0x43);
        assert_eq!(bus.borrow_mut().read(0xC000), 0x43);

        bus.borrow_mut().load(0xD000, &[0x55]);
        // Reset map is I/O at $D000: open bus until chips attach.
        assert_eq!(bus.borrow_mut().read(0xD000), 0xFF);
        // CHAREN clear with HIRAM set selects character ROM.
        bus.borrow_mut().write(0x0001, 0x33);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x55);
        bus.borrow_mut().write(0xD000, 0x66);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x55);
        bus.borrow_mut().write(0x0001, 0x30);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x66);
    }
}
