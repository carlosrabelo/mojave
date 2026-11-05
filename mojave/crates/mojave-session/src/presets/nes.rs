//! NES contract.

use mojave_core::devices::nes::CLOCK_HZ;
use mojave_core::machines::nes;

use crate::{AddressRange, Contract};

/// Preset `nes`. The program arrives on the cartridge slot.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "nes",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x8000,
        rom: None,
        ram: None,
        cartridge: Some(AddressRange {
            start: 0x8000,
            end_exclusive: 0,
        }),
        factory: nes::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::nes::CLOCK_HZ;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn nes_publishes_the_cartridge_window() {
        let registry = Registry::builtin();
        let preset = registry.lookup("nes").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x8000);
        assert!(preset.load_alias("rom").is_none());
        assert!(preset.load_alias("ram").is_none());
        assert_eq!(
            preset.load_alias("cartridge"),
            Some(AddressRange {
                start: 0x8000,
                end_exclusive: 0,
            })
        );
    }

    #[test]
    fn nes_reports_a_clock_of_1789773_hz() {
        let preset = Registry::builtin().lookup("nes").copied().unwrap();
        assert_eq!(preset.id, "nes");
        assert_eq!(CLOCK_HZ, 1_789_773);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }
}
