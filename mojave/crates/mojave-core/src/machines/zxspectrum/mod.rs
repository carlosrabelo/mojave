//! Sinclair ZX Spectrum. 16 KiB of ROM, 48 KiB of RAM, and a ULA display.

use crate::devices::sinclair::{Bridge, Cassette, KeyMatrix};
use crate::devices::zxspectrum::{CLOCK_HZ, FRAME_HZ, PortFe, Ula, Video};
use crate::{Cpu, Machine, Memory, Z80};

/// Spectrum machine. ROM ignores guest writes. RAM covers `0x4000` through the end.
///
/// The ULA paints bitmap and attributes into a 352×296 frame. Port `0xFE` reads
/// the Sinclair matrix and EAR, and stores the border colour and MIC.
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
    let ula = Ula::new();
    let video = Video::new(ula.clone());
    machine.set_video(video.clone());
    machine.add_owned_device(video);
    let keys = KeyMatrix::new();
    machine.set_keyboard(Bridge::zxspectrum(keys.clone()));
    let tape = Cassette::new();
    machine.set_cassette(tape.clone());
    let port = PortFe::new(keys, tape, ula);
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x00FE, 0x00FF, true, port.clone())
        .expect("port");
    machine.add_owned_device(port);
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

    #[test]
    fn a_frame_of_steps_wakes_a_halted_cpu() {
        use crate::Cpu;

        let mut built = machine();
        let bus = built.bus();
        // LD SP,$8000; IM 1; EI; HALT. NOP at the IM 1 vector.
        bus.borrow_mut()
            .load(0x0000, &[0x31, 0x00, 0x80, 0xED, 0x56, 0xFB, 0x76]);
        bus.borrow_mut().load(0x0038, &[0x00]);
        for _ in 0..5 {
            built.step();
        }
        // EI then HALT: interrupts arm after HALT, so one more step stays halted.
        built.step();
        assert!(built.cpu().halted());
        let mut spent = 0u32;
        while built.cpu().halted() && spent < crate::devices::zxspectrum::CYCLES_PER_FRAME + 64 {
            spent = spent.saturating_add(built.step());
        }
        assert!(!built.cpu().halted());
        let pc = built
            .cpu()
            .registers()
            .into_iter()
            .find(|r| r.name == "PC")
            .map(|r| r.value)
            .unwrap_or(0);
        assert_eq!(pc, 0x0038);
    }

    #[test]
    fn a_vram_byte_paints_a_solid_cell_inside_the_paper() {
        use crate::ScreenRegistry;

        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 352, 296);
        let bus = built.bus();
        for y in 0..8u16 {
            let addr = 0x4000 + ((y & 0x07) << 8);
            bus.borrow_mut().write(addr, 0xFF);
        }
        bus.borrow_mut().write(0x5800, 0x47);
        built.refresh();
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!(screen.get_pixel(48, 48), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(55, 55), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(56, 48), 0xFF00_0000);
        assert_eq!(screen.get_pixel(0, 0), 0xFF00_0000);
        drop(screen);
        built.bus().borrow_mut().write_port(0x00FE, 0x02);
        built.refresh();
        let screen = built.screen().unwrap();
        assert_eq!(screen.borrow().get_pixel(0, 0), 0xFF00_00D7);
    }

    #[test]
    fn a_host_z_clears_bit_1_on_port_fe() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFD);
        built.key_up(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        built.key_down(HostKey::Escape.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_typed_character_does_not_press_a_key() {
        let mut built = machine();
        built.typed_char('z');
        built.typed_char('"');
        built.typed_char('a');
        built.typed_char('\u{01}');
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        assert_eq!(built.bus().borrow_mut().read_port(0xDFFE), 0xFF);
        assert_eq!(built.bus().borrow_mut().read_port(0xFDFE), 0xFF);
        assert!(!built.accepts_text_char('"'));
    }

    #[test]
    fn a_host_quote_holds_the_quote_legend() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::Shift.id());
        built.key_down(HostKey::Quote.id());
        // SYMBOL SHIFT + P; host Caps is suppressed for the punctuation chord.
        assert_eq!(built.bus().borrow_mut().read_port(0x7FFE), 0xFD);
        assert_eq!(built.bus().borrow_mut().read_port(0xDFFE), 0xFE);
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        built.key_up(HostKey::Quote.id());
        built.key_up(HostKey::Shift.id());
        built.key_down(HostKey::Period.id());
        assert_eq!(built.bus().borrow_mut().read_port(0x7FFE), 0xF9); // SS + M
        built.key_up(HostKey::Period.id());
        built.key_down(HostKey::Control.id());
        built.key_down(HostKey::P.id());
        assert_eq!(built.bus().borrow_mut().read_port(0x7FFE), 0xFD);
        assert_eq!(built.bus().borrow_mut().read_port(0xDFFE), 0xFE);
    }

    #[test]
    fn play_feeds_ear_bits_through_port_fe_bit_6() {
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
        assert_eq!(bus.borrow_mut().read_port(0xFEFE) & 0x40, 0x40);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read_port(0xFEFE) & 0x40, 0x40);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read_port(0xFEFE) & 0x40, 0);
        built.tick(1);
        assert_eq!(bus.borrow_mut().read_port(0xFEFE) & 0x40, 0x40);
        tape.eject();
        assert_eq!(bus.borrow_mut().read_port(0xFEFE) & 0x40, 0x40);
    }
}
