//! Headless 6507 with a memory-mapped TTY inside an 8 KiB window.

use mojave_core::{Cpu, M6507, Machine, Memory, Tty};

use crate::{AddressRange, Contract};

/// Preset `m6507`: NTSC colorburst divided by 3, 8 KiB, TTY at `0x1E00`.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "m6507",
        guest_cpu_clock_hz: 1_193_182,
        default_load: 0x0000,
        rom: None,
        ram: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x2000,
        }),
        cartridge: None,
        factory: machine,
    }
}

fn machine() -> Machine<Box<dyn Cpu>> {
    let mut machine = Machine::new(Box::new(M6507::new()) as Box<dyn Cpu>);
    machine.set_guest_cpu_clock_hz(1_193_182);
    machine
        .attach_device(0x0000, 0x1E00, Memory::new(0x1E00, false))
        .expect("ram");
    let tty = Tty::new();
    machine
        .attach_device(0x1E00, 0x1E02, tty.clone())
        .expect("tty");
    machine
        .attach_device(0x1E02, 0x2000, Memory::new(0x1FE, false))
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
    fn m6507_reports_its_clock_and_ram_and_the_tty_aliases_through_the_mask() {
        let registry = Registry::builtin();
        let preset = registry.lookup("m6507").copied().unwrap();
        assert_eq!(preset.guest_cpu_clock_hz, 1_193_182);
        assert_eq!(preset.default_load, 0x0000);
        assert!(preset.load_alias("rom").is_none());
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x2000,
            })
        );
        assert_eq!(preset.id, contract().id);

        let mut machine = preset.machine();
        assert!(machine.screen().is_none());
        assert_eq!(machine.guest_cpu_clock_hz(), 1_193_182);
        assert!(!machine.cpu().halted());
        let tty = machine.tty().expect("tty");
        let bus = machine.bus();
        bus.borrow_mut().write(0x1E00, 0x41);
        assert_eq!(tty.pop_tx(), Some(0x41));
        assert!(tty.push_rx(0x22));
        assert_eq!(bus.borrow_mut().read(0x1E00), 0x22);

        let program = [0xA9, 0x41, 0x8D, 0x00, 0x3E, 0xAD, 0x00, 0x3E];
        for (index, byte) in program.iter().enumerate() {
            bus.borrow_mut()
                .write(0x1000 + u16::try_from(index).unwrap(), *byte);
        }
        bus.borrow_mut().write(0x1FFC, 0x00);
        bus.borrow_mut().write(0x1FFD, 0x10);
        machine.reset();
        machine.cpu_mut().step();
        machine.cpu_mut().step();
        assert_eq!(tty.pop_tx(), Some(0x41));
        assert!(tty.push_rx(0x5A));
        machine.cpu_mut().step();
        let accumulator = machine
            .cpu()
            .registers()
            .iter()
            .find(|register| register.name == "A")
            .unwrap()
            .value;
        assert_eq!(accumulator, 0x5A);
    }
}
