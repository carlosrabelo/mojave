//! TRS-80 Model III contract.

use mojave_core::machines::trs80m3;

use crate::{AddressRange, Contract};

/// Preset `trs80m3`. The default load address is the ROM.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "trs80m3",
        guest_cpu_clock_hz: 2_027_520,
        default_load: 0x0000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x3800,
        }),
        ram: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0,
        }),
        cartridge: None,
        factory: trs80m3::machine,
    }
}

#[cfg(test)]
mod tests {
    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn trs80m3_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("trs80m3").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, 2_027_520);
        assert_eq!(preset.default_load, 0x0000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x3800,
            })
        );
        assert_eq!(preset.default_load, preset.load_alias("rom").unwrap().start);
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0,
            })
        );
    }

    #[test]
    fn trs80m3_reports_a_clock_of_2027520_hz() {
        let preset = Registry::builtin().lookup("trs80m3").copied().unwrap();
        assert_eq!(preset.id, "trs80m3");
        assert_eq!(preset.guest_cpu_clock_hz, 2_027_520);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), 2_027_520);
    }
}
