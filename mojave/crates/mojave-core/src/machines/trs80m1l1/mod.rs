//! TRS-80 Model I Level I. 4 KiB of ROM, video RAM, and 4 KiB of RAM.

use crate::devices::trs80m1::{KeyMatrix, PortFf, Printer, Video};
use crate::{Cpu, Machine, Memory, Z80};

/// Level I machine. ROM ignores guest writes. RAM covers `0x4000`–`0x5000`.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(1_774_080);
    machine.set_screen_size(384, 192);
    machine
        .attach_device(0x0000, 0x1000, Memory::new(0x1000, true))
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
        .attach_device(0x4000, 0x5000, Memory::new(0x1000, false))
        .expect("ram");
    let port = PortFf::new();
    machine.set_cassette(port.tape());
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00FF, 0x0100, false, port.clone())
        .expect("port");
    machine.add_owned_device(port);
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;

    #[test]
    fn rom_keeps_a_loaded_byte_and_ignores_a_guest_write() {
        let built = machine();
        assert!(built.screen().is_none());
        assert_eq!(built.screen_size(), Some((384, 192)));
        assert_eq!(built.guest_cpu_clock_hz(), 1_774_080);
        let bus = built.bus();
        bus.borrow_mut().load(0x0000, &[0xC3]);
        bus.borrow_mut().write(0x0000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xC3);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        assert_eq!(bus.borrow_mut().read(0x4FFF), 0);
        bus.borrow_mut().write(0x1000, 0x55);
        assert_eq!(bus.borrow_mut().read(0x1000), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x5000), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        bus.borrow_mut().write(0x37E8, 0x55);
        assert_eq!(bus.borrow_mut().read(0x37E8), 0x3F);
        assert_eq!(bus.borrow_mut().read(0x37E7), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x37E9), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x37FF), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3801), 0);
        bus.borrow_mut().write(0x3801, 0xFF);
        assert_eq!(bus.borrow_mut().read(0x3801), 0);
        assert_eq!(bus.borrow_mut().read(0x3901), 0);
        assert_eq!(bus.borrow_mut().read(0x3BFF), 0);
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
}
