//! Headless Z80 with a port-mapped TTY and 64 KiB of RAM.

use mojave_core::{Cpu, Machine, Memory, Tty, Z80};

use crate::{AddressRange, Contract};

/// Preset `z80`: 4 MHz, RAM at the whole space, TTY on ports 0 and 1.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "z80",
        guest_cpu_clock_hz: 4_000_000,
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
    let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(4_000_000);
    machine
        .attach_device(0x0000, 0, Memory::new(0x10000, false))
        .expect("ram");
    let tty = Tty::new();
    machine
        .bus()
        .borrow_mut()
        .attach_port(0x0000, 0x0002, false, tty.clone())
        .expect("tty");
    machine.set_tty(tty);
    machine
}

#[cfg(test)]
mod tests {
    use mojave_core::Cpu;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn z80_reports_its_clock_and_ram_and_the_tty_reaches_the_host() {
        let registry = Registry::builtin();
        let preset = registry.lookup("z80").copied().unwrap();
        assert_eq!(preset.guest_cpu_clock_hz, 4_000_000);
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
        assert_eq!(machine.guest_cpu_clock_hz(), 4_000_000);
        assert!(!machine.cpu().halted());
        let tty = machine.tty().expect("tty");
        let bus = machine.bus();
        bus.borrow_mut().write_port(0x0000, 0x41);
        assert_eq!(tty.pop_tx(), Some(0x41));
        assert!(tty.push_rx(0x22));
        assert_eq!(bus.borrow_mut().read_port(0x0000), 0x22);
        bus.borrow_mut().write_port(0x0100, 0x99);
        assert_eq!(tty.pop_tx(), None);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0);
        bus.borrow_mut().write(0xFFFF, 0x7E);
        assert_eq!(bus.borrow_mut().read(0xFFFF), 0x7E);
    }
}
