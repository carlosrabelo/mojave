//! MSX1 contract.

use mojave_core::devices::msx1::CLOCK_HZ;
use mojave_core::machines::msx1;

use crate::{AddressRange, Contract};

/// Preset `msx1`. Alias `rom` is the BIOS. The default load is the cartridge base.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "msx1",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x4000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x8000,
        }),
        ram: None,
        cartridge: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0xC000,
        }),
        factory: msx1::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::msx1::CLOCK_HZ;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn msx1_publishes_rom_and_the_cartridge_window() {
        let registry = Registry::builtin();
        let preset = registry.lookup("msx1").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x4000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x8000,
            })
        );
        assert!(preset.load_alias("ram").is_none());
        assert_eq!(
            preset.load_alias("cartridge"),
            Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0xC000,
            })
        );
    }

    #[test]
    fn msx1_reports_a_clock_of_3579545_hz() {
        let preset = Registry::builtin().lookup("msx1").copied().unwrap();
        assert_eq!(preset.id, "msx1");
        assert_eq!(CLOCK_HZ, 3_579_545);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }
}
