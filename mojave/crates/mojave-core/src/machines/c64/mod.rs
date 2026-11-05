//! Commodore 64. 6510 port, banked ROMs, VIC-II, SID, two CIAs, and media slots.

use crate::devices::c64::{Bridge, CLOCK_HZ, FRAME_HZ, Map, SCREEN_HEIGHT, SCREEN_WIDTH, VicVideo};
use crate::{Cpu, M6502, Machine};

/// PAL C64 with datasette and a `.d64` diskette shortcut.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6502::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(SCREEN_WIDTH, SCREEN_HEIGHT);
    let map = Map::new();
    machine.set_keyboard(Bridge::new(map.keys()));
    machine.set_cassette(map.cassette());
    machine.set_diskette(map.diskette());
    machine.set_video(VicVideo::new(map.state()));
    machine.attach_device(0x0000, 0, map).expect("map");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;
    use crate::devices::c64::{CLOCK_HZ, FRAME_HZ, SCREEN_HEIGHT, SCREEN_WIDTH};
    use crate::{Cpu, ScreenRegistry};

    #[test]
    fn a_host_a_sets_bit_2_at_dc01_when_column_1_is_selected() {
        use crate::HostKey;

        let mut built = machine();
        let bus = built.bus();
        // CIA 1: columns out, rows in.
        bus.borrow_mut().write(0xDC02, 0xFF);
        bus.borrow_mut().write(0xDC03, 0x00);
        bus.borrow_mut().write(0xDC00, 0xFD); // select PA1
        assert_eq!(bus.borrow_mut().read(0xDC01), 0xFF);
        built.key_down(HostKey::A.id());
        assert_eq!(bus.borrow_mut().read(0xDC01), 0xFB); // PB2 clear
        built.key_up(HostKey::A.id());
        assert_eq!(bus.borrow_mut().read(0xDC01), 0xFF);
    }

    #[test]
    fn a_typed_character_does_not_press_a_key() {
        let mut built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0xDC02, 0xFF);
        bus.borrow_mut().write(0xDC03, 0x00);
        bus.borrow_mut().write(0xDC00, 0x00);
        built.typed_char('A');
        assert_eq!(bus.borrow_mut().read(0xDC01), 0xFF);
    }

    #[test]
    fn rom_keeps_a_loaded_byte_and_the_port_swaps_basic_for_ram() {
        let built = machine();
        assert!(built.screen().is_none());
        assert!(built.tty().is_none());
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert_eq!(built.frame_hz(), FRAME_HZ);
        assert_eq!(built.screen_size(), Some((SCREEN_WIDTH, SCREEN_HEIGHT)));
        let bus = built.bus();

        assert_eq!(bus.borrow_mut().read(0x0000), 0xEF);
        assert_eq!(bus.borrow_mut().read(0x0001), 0x37);

        bus.borrow_mut().load(0xA000, &[0xAA, 0xBB]);
        bus.borrow_mut().load(0xE000, &[0xCC]);
        assert_eq!(bus.borrow_mut().read(0xA000), 0xAA);
        assert_eq!(bus.borrow_mut().read(0xA001), 0xBB);
        assert_eq!(bus.borrow_mut().read(0xE000), 0xCC);

        bus.borrow_mut().write(0xA000, 0x11);
        assert_eq!(bus.borrow_mut().read(0xA000), 0xAA);

        bus.borrow_mut().write(0x0001, 0x36);
        assert_eq!(bus.borrow_mut().read(0xA000), 0x11);
        assert_eq!(bus.borrow_mut().read(0xE000), 0xCC);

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
        // Reset map is I/O: VIC-II register 0 reads 0 after reset.
        assert_eq!(bus.borrow_mut().read(0xD000), 0x00);
        bus.borrow_mut().write(0x0001, 0x33);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x55);
        bus.borrow_mut().write(0xD000, 0x66);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x55);
        bus.borrow_mut().write(0x0001, 0x30);
        assert_eq!(bus.borrow_mut().read(0xD000), 0x66);
    }

    #[test]
    fn a_vic_border_write_paints_the_next_frame() {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), SCREEN_WIDTH, SCREEN_HEIGHT);
        let bus = built.bus();
        bus.borrow_mut().write(0xD020, 0x02);
        built.refresh();
        let screen = built.screen().unwrap();
        // Display enable is clear after reset, so the window is border colour.
        assert_eq!(screen.borrow().get_pixel(0, 0), 0xFF34_2A8B);
    }

    #[test]
    fn a_sid_period_latches_at_d400() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0xD400, 0x34);
        bus.borrow_mut().write(0xD401, 0x12);
        assert_eq!(bus.borrow_mut().read(0xD400), 0x34);
        assert_eq!(bus.borrow_mut().read(0xD401), 0x12);
    }

    #[test]
    fn a_cia1_timer_raises_irq_and_cia2_raises_nmi() {
        let mut built = machine();
        let bus = built.bus();
        // CIA 1 timer A: latch 3, mask, start.
        bus.borrow_mut().write(0xDC04, 0x03);
        bus.borrow_mut().write(0xDC05, 0x00);
        bus.borrow_mut().write(0xDC0D, 0x81);
        bus.borrow_mut().write(0xDC0E, 0x01);
        assert!(!built.cpu().int_line());
        built.tick(3);
        assert!(built.cpu().int_line());

        // CIA 2 timer A → NMI.
        bus.borrow_mut().write(0xDD04, 0x02);
        bus.borrow_mut().write(0xDD05, 0x00);
        bus.borrow_mut().write(0xDD0D, 0x81);
        bus.borrow_mut().write(0xDD0E, 0x01);
        assert!(!built.cpu().nmi_line());
        built.tick(2);
        assert!(built.cpu().nmi_line());
        assert!(built.cpu().int_line());
    }

    #[test]
    fn color_ram_stores_a_nibble_at_d800() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0xD800, 0xAB);
        assert_eq!(bus.borrow_mut().read(0xD800), 0x0B);
    }

    #[test]
    fn play_feeds_ear_bits_through_port_0001_bit_4() {
        let image = {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(b"MJCS");
            bytes.push(1);
            bytes.extend_from_slice(&[0, 0, 0]);
            bytes.extend_from_slice(&4u32.to_le_bytes());
            bytes.extend_from_slice(&1u32.to_le_bytes());
            bytes.push(0b1010_0000);
            bytes
        };
        let mut built = machine();
        built.set_guest_cpu_clock_hz(1);
        let tape = built.cassette().unwrap();
        tape.set_guest_cpu_clock_hz(1);
        tape.load_image(&image).unwrap();
        tape.play().unwrap();
        let bus = built.bus();
        assert_eq!(bus.borrow_mut().read(0x0001) & 0x10, 0x10);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read(0x0001) & 0x10, 0x10);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read(0x0001) & 0x10, 0);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read(0x0001) & 0x10, 0x10);
        tape.eject();
        assert_eq!(bus.borrow_mut().read(0x0001) & 0x10, 0x10);
    }

    #[test]
    fn a_port_write_drives_cassette_mic() {
        let built = machine();
        let tape = built.cassette().unwrap();
        let bus = built.bus();
        bus.borrow_mut().write(0x0001, 0x37 | 0x08);
        assert!(tape.mic());
        bus.borrow_mut().write(0x0001, 0x37);
        assert!(!tape.mic());
    }

    #[test]
    fn an_attached_d64_sector_reads_through_the_shortcut() {
        let built = machine();
        let disk = built.diskette().unwrap();
        assert!(built.cassette().is_some());
        let mut image = vec![0u8; 174_848];
        image[0] = 0xDE;
        image[1] = 0xAD;
        disk.attach(image);
        // Re-read via the map device path: attach mutated the shared Diskette.
        let map_disk = built.diskette().unwrap();
        let sector = crate::devices::c64::read_sector(&map_disk, 1, 0).unwrap();
        assert_eq!(sector[0], 0xDE);
        assert_eq!(sector[1], 0xAD);
    }
}
