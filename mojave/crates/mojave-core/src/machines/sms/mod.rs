//! Sega Master System. Z80, work RAM, cartridge, VDP, PSG, and pads.

use std::rc::Rc;

use crate::devices::sms::{
    Bridge, CLOCK_HZ, FRAME_HZ, Map, PadsPort, PsgPort, SCREEN_HEIGHT, SCREEN_WIDTH, SmsVideo,
    VdpPort,
};
use crate::{Cpu, Machine, Z80};

/// NTSC Master System with an empty cartridge slot.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let map = Map::new();
    let state = map.state();
    machine.set_keyboard(Bridge::new(map.pads()));
    machine.set_cartridge(map.cartridge());
    machine.set_video(SmsVideo::new(Rc::clone(&state)));
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00BE, 0x00C0, true, VdpPort::new(Rc::clone(&state)))
        .expect("vdp");
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x007E, 0x0080, true, PsgPort::new(Rc::clone(&state)))
        .expect("psg");
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00DC, 0x00DE, true, PadsPort::new(state))
        .expect("pads");
    machine.attach_device(0x0000, 0, map).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::Cpu;
    use crate::ScreenRegistry;
    use crate::devices::sms::{CLOCK_HZ, SCREEN_HEIGHT, SCREEN_WIDTH};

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

    #[test]
    fn a_vram_write_through_be_appears_in_the_framebuffer() {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), SCREEN_WIDTH, SCREEN_HEIGHT);
        let bus = built.bus();
        // Display on (reg 1 = 0x40), name table at 0x3800 (reg 2 = 0x0E).
        bus.borrow_mut().write_port(0xBF, 0x40);
        bus.borrow_mut().write_port(0xBF, 0x81);
        bus.borrow_mut().write_port(0xBF, 0x0E);
        bus.borrow_mut().write_port(0xBF, 0x82);
        // Tile 0: plane 0 and plane 2 set on the leftmost pixel of row 0 → colour 5.
        bus.borrow_mut().write_port(0xBF, 0x00);
        bus.borrow_mut().write_port(0xBF, 0x40);
        bus.borrow_mut().write_port(0xBE, 0x80);
        bus.borrow_mut().write_port(0xBE, 0x00);
        bus.borrow_mut().write_port(0xBE, 0x80);
        for _ in 0..29 {
            bus.borrow_mut().write_port(0xBE, 0x00);
        }
        // Name-table entry (0,0) → pattern 0.
        bus.borrow_mut().write_port(0xBF, 0x00);
        bus.borrow_mut().write_port(0xBF, 0x40 | 0x38);
        bus.borrow_mut().write_port(0xBE, 0x00);
        bus.borrow_mut().write_port(0xBE, 0x00);
        // CRAM index 5 = mid grey.
        bus.borrow_mut().write_port(0xBF, 0x05);
        bus.borrow_mut().write_port(0xBF, 0xC0);
        bus.borrow_mut().write_port(0xBE, 0x2A);
        built.refresh();
        let screen = built.screen().unwrap();
        // Bit 7 of the tile is the leftmost pixel; the next pixel stays transparent.
        let painted = screen.borrow().get_pixel(0, 0);
        let empty = screen.borrow().get_pixel(1, 0);
        assert_ne!(painted, empty);
    }

    #[test]
    fn a_psg_period_latches_through_7f() {
        use crate::PortDevice;
        use crate::devices::sms::{Map, PsgPort};

        let map = Map::new();
        let mut port = PsgPort::new(map.state());
        port.write_port(0, 0x85);
        port.write_port(1, 0x2A);
        assert_eq!(map.state().borrow_mut().psg_mut().tone_period(0), 0x2A5);

        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write_port(0x7F, 0x85);
        bus.borrow_mut().write_port(0x7E, 0x2A);
        assert_eq!(bus.borrow_mut().read_port(0x7F), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0xBE7E), 0xFF);
    }

    #[test]
    fn vdp_frame_irq_reaches_the_cpu() {
        let mut built = machine();
        let bus = built.bus();
        // Enable frame IRQ in register 1.
        bus.borrow_mut().write_port(0xBF, 0x20);
        bus.borrow_mut().write_port(0xBF, 0x81);
        // 192 lines × 228 cycles to the start of line 192.
        built.tick(192 * 228);
        assert!(built.cpu().int_line());
        let _ = built.bus().borrow_mut().read_port(0xBF);
        built.tick(0);
        assert!(!built.cpu().int_line());
    }

    #[test]
    fn a_host_z_clears_pad1_button_1_on_dc() {
        use crate::HostKey;

        let mut built = machine();
        assert_eq!(built.bus().borrow_mut().read_port(0xDC) & 0x10, 0x10);
        built.key_down(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xDC) & 0x10, 0);
        built.key_up(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xDC) & 0x10, 0x10);
        // Pad 2 stays idle.
        assert_eq!(built.bus().borrow_mut().read_port(0xDD), 0xFF);
    }

    #[test]
    fn enter_raises_pause_nmi_while_held() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::Enter.id());
        built.tick(0);
        assert!(built.cpu().nmi_line());
        built.key_up(HostKey::Enter.id());
        built.tick(0);
        assert!(!built.cpu().nmi_line());
    }
}
