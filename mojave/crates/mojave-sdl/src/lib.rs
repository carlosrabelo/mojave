//! SDL window for screen `main`.
//!
//! `--vsd` draws snow and does not build a machine. `--machine` runs that preset.

mod args;
mod keys;
mod media;
mod present;
mod upload;

pub use args::run;
pub use media::{attach_image, eject_image};

#[cfg(test)]
mod tests {
    use mojave_core::framebuffer::{DEFAULT_HEIGHT, DEFAULT_WIDTH};
    use mojave_core::{Cpu, Framebuffer, Machine, SharedBus, Video};
    use mojave_session::{AddressRange, Contract, Registry};

    use crate::args::run_session;
    use crate::present::Limit;

    struct Idle {
        bus: Option<SharedBus>,
    }

    impl Cpu for Idle {
        fn step(&mut self) -> u32 {
            1
        }

        fn halted(&self) -> bool {
            true
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Painter;

    impl Video for Painter {
        fn refresh(&mut self, _bus: &mojave_core::SharedBus, screen: &mut Framebuffer) {
            screen.set_pixel(0, 0, 0xFF00_00AA);
        }
    }

    fn factory() -> Machine<Box<dyn Cpu>> {
        let mut machine = Machine::new(Box::new(Idle { bus: None }) as Box<dyn Cpu>);
        machine.set_video(Painter);
        machine
    }

    fn snow_pixels() -> (u32, u32) {
        let mut screen = Framebuffer::new(DEFAULT_WIDTH, DEFAULT_HEIGHT);
        screen.fill_snow();
        (screen.get_pixel(0, 0), screen.get_pixel(1, 0))
    }

    #[test]
    fn vsd_scale_1_matches_snow_and_a_machine_frame_uploads_the_painted_pixel() {
        let (snow_0, snow_1) = snow_pixels();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let (status, shown) = run_session(
            ["--vsd", "--scale", "1"],
            &Registry::builtin(),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("frame");
        assert_eq!(
            (shown.client_width, shown.client_height),
            (u32::from(DEFAULT_WIDTH), u32::from(DEFAULT_HEIGHT))
        );
        assert_eq!(shown.first_pixel, snow_0);
        assert_eq!(shown.pixel_1_0, snow_1);

        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory,
        };
        let registry = Registry::new(vec![contract]);
        let (status, shown) = run_session(
            ["--machine", "fixture", "--scale", "1"],
            &registry,
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("machine frame");
        assert_eq!(
            (shown.client_width, shown.client_height),
            (u32::from(DEFAULT_WIDTH), u32::from(DEFAULT_HEIGHT))
        );
        assert_eq!(shown.first_pixel, 0xFF00_00AA);
        assert_eq!(shown.pixel_1_0, 0xFF00_0000);

        let (status, shown) = run_session(
            ["--vsd", "--machine", "nope"],
            &Registry::builtin(),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("snow ignores the machine");
        assert_eq!(
            (shown.client_width, shown.client_height),
            (u32::from(DEFAULT_WIDTH) * 2, u32::from(DEFAULT_HEIGHT) * 2)
        );
        assert_eq!(shown.first_pixel, snow_0);

        let contract = Contract {
            id: "level-i",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: level_i_with_a,
        };
        let (status, shown) = run_session(
            ["--machine", "level-i", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("level i frame");
        assert_eq!((shown.client_width, shown.client_height), (384, 192));
        assert_eq!(shown.pixel_3_1, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }

    fn level_i_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m1l1::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    fn level_ii_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m1l2::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    #[test]
    fn the_level_ii_frame_is_384_by_192_and_paints_a() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let contract = Contract {
            id: "level-ii",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: level_ii_with_a,
        };
        let (status, shown) = run_session(
            ["--machine", "level-ii", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("level ii frame");
        assert_eq!((shown.client_width, shown.client_height), (384, 192));
        assert_eq!(shown.pixel_3_1, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }

    fn model_iii_with_a() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::trs80m3::machine();
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine
    }

    #[test]
    fn the_model_iii_frame_is_512_by_192_and_paints_a() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let contract = Contract {
            id: "model-iii",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: model_iii_with_a,
        };
        let (status, shown) = run_session(
            ["--machine", "model-iii", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("model iii frame");
        assert_eq!((shown.client_width, shown.client_height), (512, 192));
        assert_eq!(shown.pixel_3_1, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }

    fn zx80_with_glyph_29() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zx80::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.load(0x0EE8, &[0x00, 0x10, 0, 0, 0, 0, 0, 0]);
            bus.write(0x400C, 0x10);
            bus.write(0x400D, 0x40);
            bus.load(0x4010, &[0x76, 29, 0x76]);
        }
        machine
    }

    #[test]
    fn the_zx80_frame_is_256_by_192_and_paints_a_glyph() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let contract = Contract {
            id: "zx80-frame",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: zx80_with_glyph_29,
        };
        let (status, shown) = run_session(
            ["--machine", "zx80-frame", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("zx80 frame");
        assert_eq!((shown.client_width, shown.client_height), (256, 192));
        assert_eq!(shown.pixel_3_1, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }

    fn zx81_with_glyph_29() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zx81::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.load(0x1EE8, &[0x00, 0x10, 0, 0, 0, 0, 0, 0]);
            bus.write(0x400C, 0x10);
            bus.write(0x400D, 0x40);
            bus.load(0x4010, &[0x76, 29, 0x76]);
            bus.write_port(0x00FE, 0x00);
        }
        machine
    }

    #[test]
    fn the_zx81_frame_is_256_by_192_and_paints_a_glyph() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let contract = Contract {
            id: "zx81-frame",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: zx81_with_glyph_29,
        };
        let (status, shown) = run_session(
            ["--machine", "zx81-frame", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("zx81 frame");
        assert_eq!((shown.client_width, shown.client_height), (256, 192));
        assert_eq!(shown.pixel_3_1, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }

    fn zxspectrum_with_solid_cell() -> Machine<Box<dyn Cpu>> {
        let machine = mojave_core::machines::zxspectrum::machine();
        let bus = machine.bus();
        {
            let mut bus = bus.borrow_mut();
            for y in 0..8u16 {
                let addr = 0x4000 + ((y & 0x07) << 8);
                bus.write(addr, 0xFF);
            }
            bus.write(0x5800, 0x47);
        }
        machine
    }

    #[test]
    fn the_zxspectrum_frame_is_352_by_296_and_paints_a_cell() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let contract = Contract {
            id: "zxspectrum-frame",
            guest_cpu_clock_hz: 0,
            default_load: 0,
            rom: None::<AddressRange>,
            ram: None,
            cartridge: None,
            factory: zxspectrum_with_solid_cell,
        };
        let (status, shown) = run_session(
            ["--machine", "zxspectrum-frame", "--scale", "1"],
            &Registry::new(vec![contract]),
            Limit::Frames(1),
            Some("dummy"),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&stderr));
        let shown = shown.expect("zxspectrum frame");
        assert_eq!((shown.client_width, shown.client_height), (352, 296));
        assert_eq!(shown.pixel_48_48, 0xFFFF_FFFF);
        assert_eq!(shown.first_pixel, 0xFF00_0000);
    }
}
