//! Sinclair ZX Spectrum. 16 KiB of ROM and 48 KiB of RAM.

use crate::devices::zxspectrum::{CLOCK_HZ, FRAME_HZ};
use crate::{Cpu, Machine, Memory, Z80};

/// Spectrum machine. ROM ignores guest writes. RAM covers `0x4000` through the end.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(352, 296);
    machine
        .attach_device(0x0000, 0x4000, Memory::new(0x4000, true))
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
        assert!(built.tty().is_none());
        assert_eq!(built.screen_size(), Some((352, 296)));
        assert_eq!(built.guest_cpu_clock_hz(), 3_500_000);
        assert_eq!(built.frame_hz(), 50);
        let bus = built.bus();
        bus.borrow_mut().load(0x0000, &[0xC3]);
        bus.borrow_mut().write(0x0000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xC3);
        bus.borrow_mut().write(0x3FFF, 0x55);
        assert_eq!(bus.borrow_mut().read(0x3FFF), 0);
        bus.borrow_mut().load(0x3FFF, &[0xAA]);
        assert_eq!(bus.borrow_mut().read(0x3FFF), 0xAA);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        bus.borrow_mut().write(0x5800, 0x07);
        assert_eq!(bus.borrow_mut().read(0x5800), 0x07);
        bus.borrow_mut().write(0xFFFF, 0x42);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0x42);
    }
}
