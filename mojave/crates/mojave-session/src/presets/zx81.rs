//! Sinclair ZX-81 contract.

use mojave_core::devices::zx81::CLOCK_HZ;
use mojave_core::machines::zx81;

use crate::{AddressRange, Contract};

/// Preset `zx81`. The default load address is the ROM.
pub(crate) fn contract() -> Contract {
    Contract {
        id: "zx81",
        guest_cpu_clock_hz: CLOCK_HZ,
        default_load: 0x0000,
        rom: Some(AddressRange {
            start: 0x0000,
            end_exclusive: 0x2000,
        }),
        ram: Some(AddressRange {
            start: 0x4000,
            end_exclusive: 0x4400,
        }),
        factory: zx81::machine,
    }
}

#[cfg(test)]
mod tests {
    use mojave_core::devices::zx81::CLOCK_HZ;

    use super::contract;
    use crate::{AddressRange, Registry};

    #[test]
    fn zx81_publishes_rom_and_ram() {
        let registry = Registry::builtin();
        let preset = registry.lookup("zx81").copied().unwrap();
        assert_eq!(preset.id, contract().id);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.default_load, 0x0000);
        assert_eq!(
            preset.load_alias("rom"),
            Some(AddressRange {
                start: 0x0000,
                end_exclusive: 0x2000,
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
    fn zx81_reports_a_clock_of_3250000_hz() {
        let preset = Registry::builtin().lookup("zx81").copied().unwrap();
        assert_eq!(preset.id, "zx81");
        assert_eq!(CLOCK_HZ, 3_250_000);
        assert_eq!(preset.guest_cpu_clock_hz, CLOCK_HZ);
        assert_eq!(preset.machine().guest_cpu_clock_hz(), CLOCK_HZ);
    }

    #[test]
    fn zx81_spends_65000_cycles_in_a_50_hz_frame() {
        use mojave_core::devices::zx81::{CYCLES_PER_FRAME, FRAME_HZ};

        use crate::Clock;

        let preset = Registry::builtin().lookup("zx81").copied().unwrap();
        let clock = Clock::new(preset.guest_cpu_clock_hz);
        assert_eq!(FRAME_HZ, 50);
        assert_eq!(clock.cycles_per_frame(FRAME_HZ), CYCLES_PER_FRAME);
    }

    #[test]
    fn standard_rom_paints_within_fifty_frames() {
        use mojave_core::devices::zx81::FRAME_HZ;
        use mojave_core::ScreenRegistry;

        use crate::{Clock, Roms, apply_load_bins_for, step_for_frame};

        let rom = std::path::PathBuf::from(std::env::var("HOME").unwrap())
            .join("Sources/me-roms/zx81/zx81-standard.rom");
        if !rom.is_file() {
            return;
        }
        let contract = contract();
        let mut machine = contract.machine();
        let roms = Roms::empty();
        let arg = rom.to_string_lossy().into_owned();
        apply_load_bins_for(
            &mut machine.bus().borrow_mut(),
            &[&arg],
            &roms,
            &contract,
        )
        .unwrap();
        machine.reset();
        let mut screens = ScreenRegistry::new();
        let _ = machine.request_screen(&mut screens, Some("main"), 256, 192);
        let mut clock = Clock::new(contract.guest_cpu_clock_hz);
        for _ in 0..50 {
            step_for_frame(&mut machine, &mut clock, FRAME_HZ, || false);
        }
        let fb = machine.screen().unwrap();
        let screen = fb.borrow();
        let mut white = 0usize;
        for y in 0..192 {
            for x in 0..256 {
                if screen.get_pixel(x, y) == 0xFFFF_FFFF {
                    white += 1;
                }
            }
        }
        assert!(white > 0, "expected painted pixels after boot; white={white}");
    }
}
