//! Sega Master System. Z80, work RAM, and an unpaged cartridge.

use crate::devices::sms::{CLOCK_HZ, FRAME_HZ, Map, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::{Cpu, Machine, Z80};

/// NTSC Master System with an empty cartridge slot.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let map = Map::new();
    machine.set_cartridge(map.cartridge());
    machine.attach_device(0x0000, 0, map).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::Cpu;
    use crate::devices::sms::CLOCK_HZ;

    fn rom_with_entry(size: usize, code: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; size];
        bytes[..code.len()].copy_from_slice(code);
        bytes
    }

    #[test]
    fn clock_is_ntsc_and_ram_mirrors() {
        let built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert_eq!(built.frame_hz(), 60);
        assert_eq!(built.screen_size(), Some((256, 192)));
        let bus = built.bus();
        bus.borrow_mut().write(0xC100, 0x3C);
        assert_eq!(bus.borrow_mut().read(0xE100), 0x3C);
    }

    #[test]
    fn a_32k_image_resets_to_its_entry() {
        let mut built = machine();
        // NOP; JR -2 — stay at the entry so PC is observable.
        let image = rom_with_entry(0x8000, &[0x00, 0x18, 0xFE]);
        built.cartridge().unwrap().attach(image);
        built.reset();
        assert_eq!(
            built
                .cpu()
                .registers()
                .into_iter()
                .find(|r| r.name == "PC")
                .map(|r| r.value),
            Some(0x0000)
        );
        built.step();
        assert_eq!(
            built
                .cpu()
                .registers()
                .into_iter()
                .find(|r| r.name == "PC")
                .map(|r| r.value),
            Some(0x0001)
        );
    }
}
