//! TRS-80 Model III. 14 KiB of ROM with a latch window, video RAM, and 48 KiB of RAM.

use crate::devices::trs80m3::{CassettePort, Fdc, Floppy, KeyMatrix, Ports, Rom, Video};
use crate::{Cpu, Diskette, Machine, Memory, Z80};

/// Model III machine. ROM ignores guest writes. RAM covers `0x4000` through the end.
///
/// The ROM image is 14 KiB. Addresses `0x37E0`–`0x37F0` are the latch window: a
/// `load` writes those bytes under the window. The printer overlays `0x37E8`–`0x37E9`.
/// The FDC overlays `0x37EC`–`0x37EF` and ports `0xF0`–`0xF3`.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(2_027_520);
    machine.set_screen_size(512, 192);
    let disk = Diskette::new();
    machine.set_diskette(disk.clone());
    let fdc = Fdc::new(disk);
    machine
        .attach_device(0x0000, 0x3800, Rom::with_fdc(fdc.clone()))
        .expect("rom");
    let keys = KeyMatrix::new();
    machine
        .attach_device(0x3800, 0x3C00, keys.clone())
        .expect("keyboard");
    machine.set_keyboard(keys);
    machine
        .attach_device(0x3C00, 0x4000, Memory::new(0x400, false))
        .expect("vram");
    let ports = Ports::new();
    machine.set_video(Video::new(ports.clone()));
    machine
        .attach_device(0x4000, 0, Memory::new(0xC000, false))
        .expect("ram");
    let floppy = Floppy::new(ports.clone(), fdc);
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00E0, 0x00F0, true, ports.clone())
        .expect("ports");
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00F0, 0x00F5, true, floppy.clone())
        .expect("floppy");
    machine.add_owned_device(ports);
    machine.add_owned_device(floppy);
    let cassette = CassettePort::new();
    machine.set_cassette(cassette.tape());
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00FF, 0x0100, false, cassette.clone())
        .expect("cassette");
    machine.add_owned_device(cassette);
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
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        bus.borrow_mut().write(0x37E8, 0x55);
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        assert_eq!(bus.borrow_mut().read(0x37E9), 0x55);
        bus.borrow_mut().write(0x37E0, 0x12);
        assert_eq!(bus.borrow_mut().read(0x37E0), 0);
        bus.borrow_mut().write(0x37E1, 0x33);
        assert_eq!(bus.borrow_mut().read(0x37E1), 0);
        bus.borrow_mut().write(0x37ED, 0x02);
        assert_eq!(bus.borrow_mut().read(0x37ED), 0x02);
        // No diskette attached: status is not ready.
        assert_eq!(bus.borrow_mut().read(0x37EC) & 0x80, 0x80);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        bus.borrow_mut().write(0xFFFF, 0x42);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0x42);
        assert_eq!(bus.borrow_mut().read(0x3800), 0);
        bus.borrow_mut().write(0x3801, 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3801), 0);
        assert_eq!(bus.borrow_mut().read(0x3C00), 0);
        bus.borrow_mut().write(0x3C00, 0x41);
        assert_eq!(bus.borrow_mut().read(0x3C00), 0x41);
    }

    #[test]
    fn a_vram_byte_paints_the_glyph_for_a() {
        use crate::ScreenRegistry;

        let mut built = machine();
        assert_eq!(built.screen_size(), Some((512, 192)));
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 512, 192);
        built.bus().borrow_mut().write(0x3C00, 0x41);
        built.bus().borrow_mut().write(0x3C01, 0x61);
        built.refresh();
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(0, 1), 0xFF00_0000);
        assert_ne!(screen.get_pixel(3, 1), screen.get_pixel(11, 1));
    }

    #[test]
    fn port_ec_bit_2_draws_even_columns_at_double_width() {
        use crate::ScreenRegistry;

        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 512, 192);
        let bus = built.bus();
        bus.borrow_mut().write(0x3C00, 0x41);
        bus.borrow_mut().write(0x3C01, 0x81);
        built.refresh();
        {
            let screen = built.screen().unwrap();
            let screen = screen.borrow();
            assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(8, 0), 0xFFFF_FFFF);
        }
        bus.borrow_mut().write_port(0x00EC, 0x04);
        built.refresh();
        {
            let screen = built.screen().unwrap();
            let screen = screen.borrow();
            assert_eq!(screen.get_pixel(6, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(7, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(3, 1), 0xFF00_0000);
            assert_eq!(screen.get_pixel(8, 0), 0xFF00_0000);
        }
        built.reset();
        built.refresh();
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(8, 0), 0xFFFF_FFFF);
    }

    #[test]
    fn ports_e0_through_ef_decode_on_the_low_byte() {
        let mut built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4000, 0x41);
        bus.borrow_mut().write_port(0x00E0, 0x04);
        assert_eq!(bus.borrow_mut().read_port(0x00E0), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x01E0), 0xFF);
        bus.borrow_mut().write_port(0x00E4, 0xC0);
        assert_eq!(bus.borrow_mut().read_port(0x00E4), 0xFF);
        bus.borrow_mut().write_port(0x00EC, 0x0C);
        assert_eq!(bus.borrow_mut().read_port(0x00EC), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00F0) & 0x80, 0x80);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        built.reset();
        assert_eq!(bus.borrow_mut().read_port(0x00E0), 0xFF);
    }

    #[test]
    fn a_host_a_sets_bit_1_at_3801() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::A.id());
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0x02);
        built.key_up(HostKey::A.id());
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0);
        built.key_down(HostKey::Control.id());
        built.key_down(HostKey::CapsLock.id());
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0x0C);
        built.key_up(HostKey::CapsLock.id());
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0x04);
        built.raise_break();
        assert_eq!(built.bus().borrow_mut().read(0x3840), 0x04);
        assert_eq!(built.bus().borrow_mut().read(0x3840), 0x04);
        built.release_break();
        assert_eq!(built.bus().borrow_mut().read(0x3840), 0);
    }

    #[test]
    fn a_typed_character_does_not_press_a_key() {
        let mut built = machine();
        built.typed_char('@');
        built.typed_char('"');
        built.typed_char('a');
        built.typed_char('\u{01}');
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0);
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0);
        assert_eq!(built.bus().borrow_mut().read(0x3810), 0);
        assert!(!built.accepts_text_char('"'));
    }

    #[test]
    fn thirty_hz_asserts_int_only_while_mask_bit_2_is_set() {
        use crate::Cpu;

        let mut built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), 2_027_520);
        let period = 2_027_520 / 30;
        built.tick(period);
        assert!(!built.cpu().int_line());
        built.bus().borrow_mut().write_port(0x00E0, 0x04);
        built.tick(period);
        assert!(built.cpu().int_line());
        assert_eq!(built.bus().borrow_mut().read_port(0x00E0), 0xFB);
        built.bus().borrow_mut().read_port(0x00EC);
        built.tick(0);
        assert!(!built.cpu().int_line());
        built.tick(period);
        assert!(built.cpu().int_line());
        built.bus().borrow_mut().write_port(0x00E0, 0);
        built.tick(0);
        assert!(!built.cpu().int_line());
    }

    #[test]
    fn floppy_ports_mirror_the_fdc_and_do_not_change_ram() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read_port(0x00F0) & 0x80, 0x80);
        bus.borrow_mut().write_port(0x00F1, 0x02);
        assert_eq!(bus.borrow_mut().read_port(0x00F1), 0x02);
        assert_eq!(bus.borrow_mut().read_port(0x00F4), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00F5), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
    }

    #[test]
    fn an_attached_diskette_reads_through_37ef_after_a_read_command() {
        use crate::devices::trs80m3::IMAGE_LEN;

        let built = machine();
        let mut image = vec![0; IMAGE_LEN];
        image[256] = 0xC3; // track 0 sector 2
        built.diskette().unwrap().attach(image);
        let bus = built.bus();
        bus.borrow_mut().write(0x37ED, 0);
        bus.borrow_mut().write(0x37EE, 2);
        bus.borrow_mut().write(0x37EC, 0x80);
        assert_eq!(bus.borrow_mut().read(0x37EF), 0xC3);
    }

    #[test]
    fn rs232_ports_are_idle_and_do_not_move_bits_on_the_wire() {
        let mut built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read_port(0x00E8), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00EB), 0);
        bus.borrow_mut().write_port(0x00E9, 0x55);
        bus.borrow_mut().write_port(0x00EA, 0x2A);
        assert_eq!(bus.borrow_mut().read_port(0x00EA), 0x2A);
        assert_eq!(bus.borrow_mut().read_port(0x01EA), 0x2A);
        bus.borrow_mut().write_port(0x00EB, 0x41);
        assert_eq!(bus.borrow_mut().read_port(0x00EB), 0);
        bus.borrow_mut().write_port(0x00E8, 0x01);
        assert_eq!(bus.borrow_mut().read_port(0x00E8), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00EA), 0);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        built.reset();
        assert_eq!(bus.borrow_mut().read_port(0x00EB), 0);
    }
}
