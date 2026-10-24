//! TRS-80 Model I Level I. 4 KiB of ROM, video RAM, and 4 KiB of RAM.

use crate::devices::trs80m1::{Printer, Video};
use crate::{Cpu, Machine, Memory, Z80};

/// Level I machine. ROM ignores guest writes. RAM covers `0x4000`–`0x5000`.
pub fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(1_774_080);
    machine
        .attach_device(0x0000, 0x1000, Memory::new(0x1000, true))
        .expect("rom");
    machine
        .attach_device(0x37E8, 0x37E9, Printer::new())
        .expect("printer");
    machine
        .attach_device(0x3C00, 0x4000, Memory::new(0x400, false))
        .expect("vram");
    machine.set_video(Video);
    machine
        .attach_device(0x4000, 0x5000, Memory::new(0x1000, false))
        .expect("ram");
    machine
}

#[cfg(test)]
mod tests {
    use super::machine;

    #[test]
    fn rom_keeps_a_loaded_byte_and_ignores_a_guest_write() {
        let built = machine();
        assert!(built.screen().is_none());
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
    }
}
