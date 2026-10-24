//! Sinclair ZX-80. 4 KiB of ROM, 1 KiB of RAM, and a 16 KiB video mirror.

use std::cell::RefCell;
use std::rc::Rc;

use crate::devices::sinclair::{Bridge, Cassette, KeyMatrix};
use crate::devices::zx80::{CLOCK_HZ, FRAME_HZ, PortFe, Video};
use crate::{Cpu, Device, Machine, Memory, Z80};

/// Shared 1 KiB so the `0xC000` mirror writes the same cells as `0x4000`.
#[derive(Clone)]
struct Ram(Rc<RefCell<Memory>>);

impl Ram {
    fn new() -> Self {
        Self(Rc::new(RefCell::new(Memory::new(0x400, false))))
    }
}

impl Device for Ram {
    fn read(&mut self, address: u16) -> u8 {
        self.0.borrow_mut().read(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.0.borrow_mut().write(address, value);
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        Device::load(&mut *self.0.borrow_mut(), offset, bytes);
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        self.0.borrow_mut().direct_pointer(offset)
    }
}

/// ZX-80 machine. ROM ignores guest writes. RAM is 1 KiB at `0x4000`, mirrored at `0xC000`.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(CLOCK_HZ);
    machine.set_frame_hz(FRAME_HZ);
    machine.set_screen_size(256, 192);
    machine
        .attach_device(0x0000, 0x1000, Memory::new(0x1000, true))
        .expect("rom");
    let ram = Ram::new();
    machine
        .attach_device(0x4000, 0x4400, ram.clone())
        .expect("ram");
    machine.attach_device(0xC000, 0xC400, ram).expect("mirror");
    machine.set_video(Video);
    let keys = KeyMatrix::new();
    machine.set_keyboard(Bridge::new(keys.clone()));
    let port = PortFe::new(keys, Cassette::new());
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
    fn rom_ignores_writes_and_the_mirror_hits_the_same_ram() {
        let built = machine();
        assert!(built.screen().is_none());
        assert!(built.tty().is_none());
        assert_eq!(built.screen_size(), Some((256, 192)));
        assert_eq!(built.guest_cpu_clock_hz(), 3_250_000);
        assert_eq!(built.frame_hz(), 50);
        let bus = built.bus();
        bus.borrow_mut().load(0x0000, &[0xC3]);
        bus.borrow_mut().write(0x0000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xC3);
        bus.borrow_mut().write(0x0FFF, 0x55);
        assert_eq!(bus.borrow_mut().read(0x0FFF), 0);
        bus.borrow_mut().load(0x0FFF, &[0xAA]);
        assert_eq!(bus.borrow_mut().read(0x0FFF), 0xAA);
        assert_eq!(bus.borrow_mut().read(0x1000), 0xFF);
        bus.borrow_mut().load(0x4000, &[0x11, 0x22]);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x11);
        assert_eq!(bus.borrow_mut().read(0x4001), 0x22);
        assert_eq!(bus.borrow_mut().read(0xC000), 0x11);
        bus.borrow_mut().write(0x4000, 0x41);
        assert_eq!(bus.borrow_mut().read(0x4000), 0x41);
        assert_eq!(bus.borrow_mut().read(0xC000), 0x41);
        bus.borrow_mut().write(0xC00C, 0x76);
        bus.borrow_mut().write(0xC00D, 0x40);
        assert_eq!(bus.borrow_mut().read(0x400C), 0x76);
        assert_eq!(bus.borrow_mut().read(0x400D), 0x40);
        bus.borrow_mut().write(0x43FF, 0x42);
        assert_eq!(bus.borrow_mut().read(0xC3FF), 0x42);
        assert_eq!(bus.borrow_mut().read(0x4400), 0xFF);
        assert_eq!(bus.borrow_mut().read(0xC400), 0xFF);
        bus.borrow_mut().write(0xC400, 0x99);
        assert_eq!(bus.borrow_mut().read(0x4400), 0xFF);
        assert_eq!(bus.borrow_mut().read(0x8000), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0xFEFE), 0xFF);
        assert_eq!(bus.borrow_mut().read_port(0x00FE), 0xFF);
    }

    #[test]
    fn a_host_z_clears_bit_3_on_port_fe() {
        use crate::HostKey;

        let mut built = machine();
        built.key_down(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xF7);
        built.key_up(HostKey::Z.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        built.key_down(HostKey::Escape.id());
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_typed_z_is_unshifted_and_a_quote_holds_shift() {
        let mut built = machine();
        built.typed_char('z');
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xF7);
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        built.typed_char('"');
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xEF);
        assert_eq!(built.bus().borrow_mut().read_port(0xDFFE), 0xFE);
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        built.typed_char('a');
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
        assert_eq!(built.bus().borrow_mut().read_port(0xFDFE), 0xEF);
        built.typed_char('\u{01}');
        assert_eq!(built.bus().borrow_mut().read_port(0xFDFE), 0xFF);
    }
}
