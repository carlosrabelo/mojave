//! Sinclair ZX Spectrum contract.

use mojave_core::devices::zxspectrum::CLOCK_HZ;
use mojave_core::machines::zxspectrum;

use crate::{AddressRange, Contract};

/// Preset `zxspectrum`. The default load address is the ROM.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "zxspectrum",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x0000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x4000,
        }),
        ram: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0,
        }),
        cartridge: None,
        factory: zxspectrum::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::zxspectrum::{CLOCK_HZ, CYCLES_PER_FRAME, FRAME_HZ};

    use super::contract;
    use crate::{AddressRange, Clock, Registry};

    #[test]
    fn zxspectrum_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("zxspectrum").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x0000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x4000,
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
    fn zxspectrum_reports_a_clock_of_3500000_hz() {
        let preset = Registry::builtin().lookup("zxspectrum").copied().unwrap();
        assert_eq!(preset.id, "zxspectrum");
        assert_eq!(CLOCK_HZ, 3_500_000);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }

    #[test]
    fn zxspectrum_spends_70000_cycles_in_a_50_hz_frame() {
        let preset = Registry::builtin().lookup("zxspectrum").copied().unwrap();
        let clock = Clock::new(preset.guest_cpu_clock_hz);
        assert_eq!(FRAME_HZ, 50);
        assert_eq!(clock.cycles_per_frame(FRAME_HZ), CYCLES_PER_FRAME);
        assert_eq!(CYCLES_PER_FRAME, 70_000);
    }
}
