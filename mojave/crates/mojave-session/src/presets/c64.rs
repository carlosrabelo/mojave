//! Commodore 64 contract.

use mojave_core::devices::c64::CLOCK_HZ;
use mojave_core::machines::c64;

use crate::{AddressRange, Contract};

/// Preset `c64`. Default load is `ram` at `$0800`. Alias `rom` is the KERNAL.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "c64",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x0800,
        rom: Some(AddressRange {
            start: 0xE000,
            end_exclusive: 0,
        }),
        ram: Some(AddressRange {
            start: 0x0800,
            end_exclusive: 0,
        }),
        cartridge: None,
        factory: c64::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::c64::CLOCK_HZ;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn c64_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("c64").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x0800);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0xE000,
                end_exclusive: 0,
            })
        );
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x0800,
                end_exclusive: 0,
            })
        );
        assert_eq!(preset.default_load, preset.load_alias("ram").unwrap().start);
    }

    #[test]
    fn c64_reports_a_clock_of_985248_hz() {
        let preset = Registry::builtin().lookup("c64").copied().unwrap();
        assert_eq!(preset.id, "c64");
        assert_eq!(CLOCK_HZ, 985_248);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }
}
