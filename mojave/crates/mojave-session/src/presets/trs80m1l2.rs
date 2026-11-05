//! TRS-80 Model I Level II contract.

use mojave_core::machines::trs80m1l2;

use crate::{AddressRange, Contract};

/// Preset `trs80m1l2`. The default load address is the ROM.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "trs80m1l2",
        guest_cpu_clock_hz: 1_774_080,
        default_load: 0x0000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x3000,
        }),
        ram: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0x8000,
        }),
        cartridge: None,
        factory: trs80m1l2::machine,
    }
}

#[cfg(test)]
mod tests {
    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn trs80m1l2_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("trs80m1l2").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, 1_774_080);
        assert_eq!(preset.default_load, 0x0000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x3000,
            })
        );
        assert_eq!(preset.default_load, preset.load_alias("rom").unwrap().start);
        assert_eq!(
            preset.load_alias("ram"),
            Some(AddressRange {
                start: 0x4000,
                end_exclusive: 0x8000,
            })
        );
    }

    #[test]
    fn trs80m1l2_reports_a_clock_of_1774080_hz() {
        let preset = Registry::builtin().lookup("trs80m1l2").copied().unwrap();
        assert_eq!(preset.id, "trs80m1l2");
        assert_eq!(preset.guest_cpu_clock_hz, 1_774_080);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), 1_774_080);
    }
}
