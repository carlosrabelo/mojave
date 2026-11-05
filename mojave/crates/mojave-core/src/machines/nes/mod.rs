//! Nintendo Entertainment System. 6502 without decimal mode, 2 KiB RAM, mapper 0.

use crate::devices::nes::{CLOCK_HZ, FRAME_HZ, Map, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::{Cpu, M6502, Machine};

/// NTSC NES with an empty cartridge slot.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6502::without_decimal_mode()) as Box<dyn Cpu>);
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
    use crate::devices::nes::CLOCK_HZ;

    fn nrom_with_reset(entry: u16, code: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 16 + 16_384];
        bytes[0..4].copy_from_slice(b"NES\x1a");
        bytes[4] = 1;
        bytes[5] = 0;
        let prg = &mut bytes[16..];
        let start = usize::from(entry.wrapping_sub(0x8000)) & 0x3FFF;
        prg[start..start + code.len()].copy_from_slice(code);
        prg[0x3FFC] = entry as u8;
        prg[0x3FFD] = (entry >> 8) as u8;
        bytes
    }

    #[test]
    fn clock_is_ntsc_and_ram_mirrors() {
        let built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert_eq!(built.frame_hz(), 60);
        assert_eq!(built.screen_size(), Some((256, 240)));
        let bus = built.bus();
        bus.borrow_mut().write(0x0010, 0x3C);
        assert_eq!(bus.borrow_mut().read(0x0810), 0x3C);
        assert_eq!(bus.borrow_mut().read(0x1810), 0x3C);
    }

    #[test]
    fn a_mapper_0_image_runs_from_the_reset_vector() {
        let mut built = machine();
        // NOP; NOP at $8000.
        let image = nrom_with_reset(0x8000, &[0xEA, 0xEA]);
        built.cartridge().unwrap().attach(image);
        built.reset();
        assert_eq!(
            built
                .cpu()
                .registers()
                .into_iter()
                .find(|r| r.name == "PC")
                .map(|r| r.value),
            Some(0x8000)
        );
        built.step();
        assert_eq!(
            built
                .cpu()
                .registers()
                .into_iter()
                .find(|r| r.name == "PC")
                .map(|r| r.value),
            Some(0x8001)
        );
    }

    #[test]
    fn sed_leaves_decimal_clear() {
        let mut built = machine();
        let image = nrom_with_reset(0x8000, &[0xF8]); // SED
        built.cartridge().unwrap().attach(image);
        built.reset();
        built.step();
        let p = built
            .cpu()
            .registers()
            .into_iter()
            .find(|r| r.name == "P")
            .map(|r| r.value)
            .unwrap();
        assert_eq!(p & 0x08, 0);
    }
}
