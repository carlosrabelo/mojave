//! Headless 6502 with a memory-mapped TTY and 64 KiB of RAM.

use mojave_core::{Cpu, M6502, Machine, Memory, Tty};

use crate::{AddressRange, Contract};

/// Preset `m6502`: 1 MHz, RAM through the end of the space, TTY at `0xFFE0`.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "m6502",
        guest_cpu_clock_hz: 1_000_000,
        default_load: 0x0000,
        rom: None,
        ram: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0,
        }),
        cartridge: None,
        factory: machine,
    }
}

fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6502::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(1_000_000);
    machine
        .attach_device(0x0000, 0xFFE0, Memory::new(0xFFE0, false))
        .expect("ram");
    let tty = Tty::new();
    machine
        .attach_device(0xFFE0, 0xFFE2, tty.clone())
        .expect("tty");
    machine
        .attach_device(0xFFE2, 0, Memory::new(0x1E, false))
        .expect("ram");
    machine.set_tty(tty);
    machine
}

#[cfg(test)]
mod tests {
    use mojave_core::Cpu;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn m6502_reports_its_clock_and_ram_and_the_tty_reaches_the_host() {
        let registry = Registry::builtin();
        let preset = registry.lookup("m6502").copied().unwrap();
        assert_eq!(preset.guest_cpu_clock_hz, 1_000_000);
        assert_eq!(preset.default_load, 0x0000);
        assert!(preset.load_alias("rom").is_none());
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0,
            })
        );
        assert_eq!(preset.id, contract().id);

        let machine = preset.machine();
        assert!(machine.screen().is_none());
        assert_eq!(machine.guest_cpu_clock_hz(), 1_000_000);
        assert!(!machine.cpu().halted());
        let tty = machine.tty().expect("tty");
        let bus = machine.bus();
        bus.borrow_mut().write(0xFFE0, 0x41);
        assert_eq!(tty.pop_tx(), Some(0x41));
        assert!(tty.push_rx(0x22));
        assert_eq!(bus.borrow_mut().read(0xFFE0), 0x22);
        bus.borrow_mut().write(0xFFFC, 0x34);
        bus.borrow_mut().write(0xFFFD, 0x12);
        assert_eq!(bus.borrow_mut().read(0xFFFC), 0x34);
        assert_eq!(bus.borrow_mut().read(0xFFFD), 0x12);
        bus.borrow_mut().write(0x0000, 0xEA);
        assert_eq!(bus.borrow_mut().read(0x0000), 0xEA);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0);
    }
}
