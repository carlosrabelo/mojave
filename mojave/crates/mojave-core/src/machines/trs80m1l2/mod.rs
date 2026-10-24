//! TRS-80 Model I Level II. 12 KiB of ROM, video RAM, and 16 KiB of RAM.

mod expansion;

use crate::devices::trs80m1::{KeyMatrix, PortFf, Printer, Video};
use crate::{Cpu, Machine, Memory, Z80};

use expansion::ExpansionPorts;

/// Level II machine. ROM ignores guest writes. Base RAM covers `0x4000`–`0x8000`.
/// Expansion RAM covers `0x8000`–`0x10000`.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(1_774_080);
    machine.set_screen_size(384, 192);
    machine
        .attach_device(0x0000, 0x3000, Memory::new(0x3000, true))
        .expect("rom");
    machine
        .attach_device(0x37E8, 0x37E9, Printer::new())
        .expect("printer");
    let keys = KeyMatrix::new();
    machine
        .attach_device(0x3800, 0x3C00, keys.clone())
        .expect("keyboard");
    machine.set_keyboard(keys);
    machine
        .attach_device(0x3C00, 0x4000, Memory::new(0x400, false))
        .expect("vram");
    machine.set_video(Video);
    machine
        .attach_device(0x4000, 0x8000, Memory::new(0x4000, false))
        .expect("ram");
    machine
        .attach_device(0x8000, 0, Memory::new(0x8000, false))
        .expect("expansion");
    let port = PortFf::new();
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00FF, 0x0100, false, port.clone())
        .expect("port");
    machine.add_owned_device(port);
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00E8, 0x00F0, true, ExpansionPorts::new())
        .expect("expansion ports");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;

    #[test]
    fn rom_keeps_a_loaded_byte_and_base_ram_holds_sixteen_kib() {
        let built = machine();
        assert!(built.screen().is_none());
        let bus = built.bus();
        bus.borrow_mut().load(0x0000, &[0xC3]);
        bus.borrow_mut().write(0x0000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xC3);
        bus.borrow_mut().write(0x2FFF, 0x55);
        assert_eq!(bus.borrow_mut().read(0x2FFF), 0);
        bus.borrow_mut().load(0x2FFF, &[0xAA]);
        assert_eq!(bus.borrow_mut().read(0x2FFF), 0xAA);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        bus.borrow_mut().write(0x7FFF, 0x42);
        assert_eq!(bus.borrow_mut().read(0x7FFF), 0x42);
        assert_eq!(bus.borrow_mut().read(0x3000), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        bus.borrow_mut().write(0x37E8, 0x55);
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        assert_eq!(bus.borrow_mut().read(0x37E7), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x37E9), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3801), 0);
        bus.borrow_mut().write(0x3801, 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3801), 0);
        assert_eq!(bus.borrow_mut().read(0x3901), 0);
        assert_eq!(bus.borrow_mut().read(0x3BFF), 0);
        bus.borrow_mut().write(0x8000, 0x99);
        assert_eq!(bus.borrow_mut().read(0x8000), 0x99);
        bus.borrow_mut().write(0xFFFF, 0x7E);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0x7E);
    }

    #[test]
    fn a_vram_byte_paints_the_family_glyph_for_a() {
        use crate::ScreenRegistry;

        let mut built = machine();
        assert_eq!(built.screen_size(), Some((384, 192)));
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 384, 192);
        built.bus().borrow_mut().write(0x3C00, 0x41);
        built.refresh();
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(0, 1), 0xFF00_0000);
    }

    #[test]
    fn port_ff_idle_is_c0_and_bit_3_clears_bit_6() {
        let built = machine();
        let bus = built.bus();
        assert_eq!(bus.borrow_mut().read_port(0x00FF), 0xC0);
        bus.borrow_mut().write_port(0x00FF, 0x08);
        assert_eq!(bus.borrow_mut().read_port(0x00FF), 0x80);
        bus.borrow_mut().write_port(0x01FF, 0x00);
        assert_eq!(bus.borrow_mut().read_port(0x00FF), 0x80);
    }

    #[test]
    fn port_ff_bit_3_draws_even_columns_at_double_width() {
        use crate::ScreenRegistry;

        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 384, 192);
        let bus = built.bus();
        bus.borrow_mut().write(0x3C00, 0x41);
        bus.borrow_mut().write(0x3C01, 0x81);
        built.refresh();
        {
            let screen = built.screen().unwrap();
            let screen = screen.borrow();
            assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(6, 0), 0xFFFF_FFFF);
        }
        bus.borrow_mut().write_port(0x00FF, 0x08);
        built.refresh();
        {
            let screen = built.screen().unwrap();
            let screen = screen.borrow();
            assert_eq!(screen.get_pixel(6, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(7, 1), 0xFFFF_FFFF);
            assert_eq!(screen.get_pixel(3, 1), 0xFF00_0000);
            assert_eq!(screen.get_pixel(6, 0), 0xFF00_0000);
        }
        built.reset();
        assert_eq!(built.bus().borrow_mut().read_port(0x00FF), 0xC0);
        built.refresh();
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(6, 0), 0xFFFF_FFFF);
    }

    #[test]
    fn a_host_a_sets_bit_1_at_3801() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::A.id());
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0x02);
        built.key_up(HostKey::A.id());
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0);
    }

    #[test]
    fn a_typed_at_is_unshifted_and_a_quote_holds_shift() {
        let mut built = machine();
        built.typed_char('@');
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0);
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0x01);
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0);
        built.typed_char('"');
        assert_eq!(built.bus().borrow_mut().read(0x3810), 0x04);
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0x01);
        assert_eq!(built.bus().borrow_mut().read(0x3810), 0);
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0);
        built.typed_char('a');
        assert_eq!(built.bus().borrow_mut().read(0x3880), 0);
        assert_eq!(built.bus().borrow_mut().read(0x3801), 0x02);
    }

    #[test]
    fn expansion_ports_read_ff_and_do_not_change_ram() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().write(0x4000, 0x41);
        bus.borrow_mut().write_port(0x00E8, 0x55);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        assert_eq!(bus.borrow_mut().read_port(0x00E8), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00EF), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x01E8), 0xFF);
        bus.borrow_mut().write_port(0x00F0, 0x22);
        assert_eq!(bus.borrow_mut().read_port(0x00F0), 0xFF);
    }
}
