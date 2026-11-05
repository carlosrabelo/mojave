//! Sega Master System contract.

use mojave_core::devices::sms::CLOCK_HZ;
use mojave_core::machines::sms;

use crate::{AddressRange, Contract};

/// Preset `sms`. The program arrives on the cartridge slot.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "sms",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x0000,
        rom: None,
        ram: None,
        cartridge: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0xC000,
        }),
        factory: sms::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::sms::CLOCK_HZ;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn sms_publishes_the_cartridge_window() {
        let registry = Registry::builtin();
        let preset = registry.lookup("sms").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x0000);
        assert!(preset.load_alias("rom").is_none());
        assert!(preset.load_alias("ram").is_none());
        assert_eq!(
            preset.load_alias("cartridge"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0xC000,
            })
        );
    }

    #[test]
    fn sms_reports_a_clock_of_3579545_hz() {
        let preset = Registry::builtin().lookup("sms").copied().unwrap();
        assert_eq!(preset.id, "sms");
        assert_eq!(CLOCK_HZ, 3_579_545);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }
}
