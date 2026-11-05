//! Nintendo Entertainment System. 6502 without decimal mode, PPU, APU, mapper 0.

use crate::devices::nes::{Bridge, CLOCK_HZ, FRAME_HZ, Map, NesVideo, SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::{Cpu, M6502, Machine};

/// NTSC NES with an empty cartridge slot.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6502::without_decimal_mode()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let map = Map::new();
    machine.set_keyboard(Bridge::new(map.pads()));
    machine.set_cartridge(map.cartridge());
    machine.set_video(NesVideo::new(map.state()));
    machine.attach_device(0x0000, 0, map).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::Cpu;
    use crate::ScreenRegistry;
    use crate::devices::nes::{CLOCK_HZ, SCREEN_HEIGHT, SCREEN_WIDTH};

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
        let image = nrom_with_reset(0x8000, &[0xF8]);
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

    #[test]
    fn an_apu_period_latches_at_4000() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4015, 0x01);
        bus.borrow_mut().write(0x4000, 0x1F);
        bus.borrow_mut().write(0x4002, 0x34);
        bus.borrow_mut().write(0x4003, 0x04);
        // Length load side effect; timer high bits 2:0 are 4 → period 0x434.
        assert_eq!(bus.borrow_mut().read(0x4015) & 0x01, 0x01);
    }

    #[test]
    fn a_nametable_byte_paints_a_tile() {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), SCREEN_WIDTH, SCREEN_HEIGHT);
        let bus = built.bus();
        // CHR RAM tile 1: solid bitplane in the low pattern table.
        bus.borrow_mut().write(0x2006, 0x00);
        bus.borrow_mut().write(0x2006, 0x10); // tile 1 plane 0
        for _ in 0..8 {
            bus.borrow_mut().write(0x2007, 0xFF);
        }
        for _ in 0..8 {
            bus.borrow_mut().write(0x2007, 0x00);
        }
        // Nametable: tile 1 at (0,0).
        bus.borrow_mut().write(0x2006, 0x20);
        bus.borrow_mut().write(0x2006, 0x00);
        bus.borrow_mut().write(0x2007, 0x01);
        // Palette: universal bg + colour 1.
        bus.borrow_mut().write(0x2006, 0x3F);
        bus.borrow_mut().write(0x2006, 0x00);
        bus.borrow_mut().write(0x2007, 0x0F);
        bus.borrow_mut().write(0x2006, 0x3F);
        bus.borrow_mut().write(0x2006, 0x01);
        bus.borrow_mut().write(0x2007, 0x20);
        // Enable background; clear scroll after PPUADDR.
        bus.borrow_mut().write(0x2000, 0x00);
        bus.borrow_mut().write(0x2001, 0x1E);
        bus.borrow_mut().write(0x2005, 0x00);
        bus.borrow_mut().write(0x2005, 0x00);
        built.refresh();
        let screen = built.screen().unwrap();
        assert_ne!(
            screen.borrow().get_pixel(0, 0),
            screen.borrow().get_pixel(8, 0)
        );
    }

    #[test]
    fn ppu_nmi_and_apu_frame_irq_reach_the_cpu() {
        use crate::Cpu;

        let mut built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x2000, 0x80); // NMI on vblank
        // Line 241 dot 1: (241 * 341 + 1) / 3 CPU cycles.
        let nmi_cycles = (241u32 * 341 + 1).div_ceil(3);
        built.tick(nmi_cycles);
        assert!(built.cpu().nmi_line());

        let mut built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4017, 0x00); // 4-step, IRQ enabled
        built.tick(14_916);
        assert!(built.cpu().int_line());
    }

    #[test]
    fn a_host_z_strobes_as_pad1_a() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::Z.id());
        let bus = built.bus();
        bus.borrow_mut().write(0x4016, 1);
        bus.borrow_mut().write(0x4016, 0);
        assert_eq!(bus.borrow_mut().read(0x4016) & 1, 1);
        assert_eq!(bus.borrow_mut().read(0x4016) & 1, 0);
        built.key_up(HostKey::Z.id());
        bus.borrow_mut().write(0x4016, 1);
        bus.borrow_mut().write(0x4016, 0);
        assert_eq!(bus.borrow_mut().read(0x4016) & 1, 0);
        // Pad 2 stays idle.
        assert_eq!(bus.borrow_mut().read(0x4017) & 1, 0);
    }
}
