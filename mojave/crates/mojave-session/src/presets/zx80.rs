//! Sinclair ZX-80 contract.

use mojave_core::machines::zx80;

use crate::{AddressRange, Contract};

/// Preset `zx80`. The default load address is the ROM.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "zx80",
        guest_cpu_clock_hz: 3_250_000,
        default_load: 0x0000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x1000,
        }),
        ram: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0x4400,
        }),
        factory: zx80::machine,
    }
}

#[cfg(test)]
mod tests {
    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn zx80_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("zx80").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, 3_250_000);
        assert_eq!(preset.default_load, 0x0000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x1000,
            })
        );
        assert_eq!(preset.default_load, preset.load_alias("rom").unwrap().start);
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0x4400,
            })
        );
    }

    #[test]
    fn zx80_reports_a_clock_of_3250000_hz() {
        let preset = Registry::builtin().lookup("zx80").copied().unwrap();
        assert_eq!(preset.id, "zx80");
        assert_eq!(preset.guest_cpu_clock_hz, 3_250_000);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), 3_250_000);
    }
}
