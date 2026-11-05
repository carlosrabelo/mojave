//! ZX-81 ULA video. FAST/SLOW select INT vs NMI; the frame walk paints either way.

use std::cell::RefCell;
use std::rc::Rc;

use crate::framebuffer::Framebuffer;
use crate::{Device, SharedBus, Video as VideoDraw};

use super::display::{Item, walk};
use super::glyph::bitmap;

/// Guest CPU clock.
pub const CLOCK_HZ: u32 = 3_250_000;

/// Frames per second.
pub const FRAME_HZ: u32 = 50;

/// Guest cycles in one frame: `CLOCK_HZ / FRAME_HZ`.
pub const CYCLES_PER_FRAME: u32 = CLOCK_HZ / FRAME_HZ;

/// Guest cycles in one television scanline (FAST `HALT` wake, same as the ZX-80).
pub const CYCLES_PER_SCANLINE: u32 = 207;

const I: u8 = 0x1E;
const COLUMNS: u16 = 32;
const ROWS: u16 = 24;
const CELL: u16 = 8;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

#[derive(Default)]
struct State {
    /// NMI generator latch. Off is FAST; on is SLOW.
    generator: bool,
    nmi_elapsed: u32,
    nmi_asserted: bool,
    irq_elapsed: u32,
    irq_asserted: bool,
}

/// Frame walk into `main`. Missing display files stay black.
///
/// A write whose low port byte is `0xFE` enables the generator (SLOW). `0xFD`
/// disables it (FAST). The data byte is ignored. While SLOW, one NMI fires per
/// frame (border portion). While FAST, INT fires once per scanline so a `HALT`
/// in the display file wakes. A frame-level build paints from `D_FILE` in both
/// modes; cycle-accurate FAST blanking while BASIC runs is out of scope.
#[derive(Clone, Default)]
pub struct Video {
    state: Rc<RefCell<State>>,
}

impl Video {
    /// Generator off (FAST). Scanline INT is armed; NMI is not.
    pub fn new() -> Self {
        Self::default()
    }

    /// Enable (SLOW) or disable (FAST) the NMI generator. The port data byte is ignored.
    pub fn set_generator(&self, on: bool) {
        let mut state = self.state.borrow_mut();
        state.generator = on;
        if on {
            state.irq_elapsed = 0;
            state.irq_asserted = false;
        } else {
            state.nmi_elapsed = 0;
            state.nmi_asserted = false;
        }
    }

}

impl Device for Video {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn tick(&mut self, cycles: u32) {
        let mut state = self.state.borrow_mut();
        state.nmi_asserted = false;
        state.irq_asserted = false;
        if state.generator {
            state.nmi_elapsed = state.nmi_elapsed.saturating_add(cycles);
            if state.nmi_elapsed >= CYCLES_PER_FRAME {
                state.nmi_elapsed %= CYCLES_PER_FRAME;
                state.nmi_asserted = true;
            }
        } else {
            state.irq_elapsed = state.irq_elapsed.saturating_add(cycles);
            if state.irq_elapsed >= CYCLES_PER_SCANLINE {
                state.irq_elapsed %= CYCLES_PER_SCANLINE;
                state.irq_asserted = true;
            }
        }
    }

    fn reset(&mut self) {
        *self.state.borrow_mut() = State::default();
    }

    fn irq(&self) -> bool {
        self.state.borrow().irq_asserted
    }

    fn nmi(&self) -> bool {
        self.state.borrow().nmi_asserted
    }
}

impl VideoDraw for Video {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        screen.fill(BLACK);
        let mut column = 0_u16;
        let mut row = 0_u16;
        for item in walk(bus) {
            match item {
                Item::Delimiter => {
                    column = 0;
                    row += 1;
                    if row >= ROWS {
                        break;
                    }
                }
                Item::Cell(cell) => {
                    if column < COLUMNS && row < ROWS {
                        paint(screen, bus, column, row, cell);
                    }
                    column = column.saturating_add(1);
                }
            }
        }
    }
}

fn paint(
    screen: &mut Framebuffer,
    bus: &SharedBus,
    column: u16,
    row: u16,
    cell: super::display::Cell,
) {
    let bits = bitmap(bus, I, cell);
    let origin_x = column * CELL;
    let origin_y = row * CELL;
    for dy in 0..CELL {
        let line = bits[usize::from(dy)];
        for dx in 0..CELL {
            let bit = u8::try_from(7u16 - dx).unwrap_or(0);
            let on = line & (1 << bit) != 0;
            let color = if on { WHITE } else { BLACK };
            screen.set_pixel(origin_x + dx, origin_y + dy, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::machines::zx81::machine;
    use crate::{Cpu, Machine, ScreenRegistry};

    use super::{BLACK, CLOCK_HZ, CYCLES_PER_FRAME, CYCLES_PER_SCANLINE, FRAME_HZ, WHITE};
    use crate::devices::zx81::{D_FILE, HALT};

    const GLYPH_29: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];

    fn with_screen() -> Machine<Box<dyn Cpu>> {
        let mut built = machine();
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 256, 192);
        built
    }

    fn load_file(built: &Machine<Box<dyn Cpu>>, file: &[u8]) {
        let bus = built.bus();
        let mut bus = bus.borrow_mut();
        bus.load(0x1EE8, &GLYPH_29);
        bus.load(0x1E08, &[0xFF; 8]);
        bus.write(D_FILE, 0x10);
        bus.write(D_FILE + 1, 0x40);
        bus.load(0x4010, file);
    }

    fn enable_slow(built: &Machine<Box<dyn Cpu>>) {
        built.bus().borrow_mut().write_port(0x00FE, 0x00);
    }

    fn shown(file: &[u8]) -> Machine<Box<dyn Cpu>> {
        let mut built = with_screen();
        load_file(&built, file);
        enable_slow(&built);
        built.refresh();
        built
    }

    fn pixel(built: &Machine<Box<dyn Cpu>>, x: u16, y: u16) -> u32 {
        built.screen().unwrap().borrow().get_pixel(x, y)
    }

    #[test]
    fn fifty_hz_is_65000_cycles_and_main_is_256_by_192() {
        assert_eq!(CLOCK_HZ / FRAME_HZ, CYCLES_PER_FRAME);
        assert_eq!(CLOCK_HZ, 3_250_000);
        let built = shown(&[HALT, HALT]);
        let screen = built.screen().unwrap();
        let screen = screen.borrow();
        assert_eq!((screen.width(), screen.height()), (256, 192));
        assert_eq!(built.frame_hz(), 50);
    }

    #[test]
    fn fast_and_slow_both_paint_the_display_file() {
        let mut built = with_screen();
        load_file(&built, &[HALT, 29, HALT]);
        built.screen().unwrap().borrow_mut().set_pixel(0, 0, WHITE);
        built.refresh();
        assert_eq!(pixel(&built, 7, 0), WHITE);
        assert_eq!(pixel(&built, 0, 0), BLACK);
        assert!(!built.cpu().nmi_line());

        enable_slow(&built);
        built.refresh();
        assert_eq!(pixel(&built, 7, 0), WHITE);
        assert_eq!(pixel(&built, 0, 0), BLACK);
    }

    #[test]
    fn out_fe_ignores_the_data_byte_including_bit_7() {
        let mut built = with_screen();
        load_file(&built, &[HALT, 29, HALT]);
        built.bus().borrow_mut().write_port(0xFEFE, 0x80);
        built.tick(CYCLES_PER_FRAME);
        assert!(built.cpu().nmi_line());
        built.bus().borrow_mut().write_port(0xFFFD, 0xFF);
        built.tick(CYCLES_PER_FRAME);
        assert!(!built.cpu().nmi_line());
        built.tick(CYCLES_PER_SCANLINE);
        assert!(built.cpu().int_line());
    }

    #[test]
    fn a_missing_display_file_is_a_black_frame() {
        let mut built = with_screen();
        enable_slow(&built);
        built.screen().unwrap().borrow_mut().set_pixel(0, 0, WHITE);
        built.refresh();
        assert_eq!(pixel(&built, 0, 0), BLACK);
        assert_eq!(pixel(&built, 255, 191), BLACK);
        assert_eq!(pixel(&built, 128, 96), BLACK);
    }

    #[test]
    fn glyph_29_paints_the_inline_bytes_and_bit_7_inverts_them() {
        let built = shown(&[HALT, 29, HALT]);
        assert_eq!(pixel(&built, 7, 0), WHITE);
        assert_eq!(pixel(&built, 0, 0), BLACK);
        assert_eq!(pixel(&built, 0, 7), WHITE);
        assert_eq!(pixel(&built, 7, 7), BLACK);
        assert_eq!(pixel(&built, 8, 0), BLACK);

        let inverse = shown(&[HALT, 29 | 0x80, HALT]);
        assert_eq!(pixel(&inverse, 7, 0), BLACK);
        assert_eq!(pixel(&inverse, 0, 0), WHITE);
        assert_eq!(pixel(&inverse, 0, 7), BLACK);
        assert_eq!(pixel(&inverse, 7, 7), WHITE);
    }

    #[test]
    fn a_code_with_bit_6_set_does_not_draw_a_glyph() {
        let built = shown(&[HALT, 0x41, 0x5D, HALT]);
        assert_eq!(pixel(&built, 0, 0), BLACK);
        assert_eq!(pixel(&built, 7, 0), BLACK);
        assert_eq!(pixel(&built, 8, 0), BLACK);
        assert_eq!(pixel(&built, 15, 0), BLACK);
        assert_eq!(pixel(&built, 0, 7), BLACK);
    }

    #[test]
    fn reset_returns_to_fast_without_nmi() {
        use crate::Cpu;

        let mut built = with_screen();
        load_file(&built, &[HALT, 29, HALT]);
        enable_slow(&built);
        built.tick(CYCLES_PER_FRAME);
        assert!(built.cpu().nmi_line());
        built.reset();
        built.tick(CYCLES_PER_FRAME);
        assert!(!built.cpu().nmi_line());
        built.tick(CYCLES_PER_SCANLINE);
        assert!(built.cpu().int_line());
        built.refresh();
        assert_eq!(pixel(&built, 7, 0), WHITE);
    }

    #[test]
    fn slow_asserts_nmi_once_per_frame_and_fast_does_not() {
        use crate::Cpu;

        let mut built = machine();
        assert_eq!(built.guest_cpu_clock_hz(), CLOCK_HZ);
        assert!(!built.cpu().nmi_line());
        built.tick(CYCLES_PER_FRAME);
        assert!(!built.cpu().nmi_line());

        enable_slow(&built);
        built.tick(CYCLES_PER_FRAME - 1);
        assert!(!built.cpu().nmi_line());
        built.tick(1);
        assert!(built.cpu().nmi_line());
        built.tick(1);
        assert!(!built.cpu().nmi_line());

        built.bus().borrow_mut().write_port(0x00FD, 0x00);
        built.tick(CYCLES_PER_FRAME);
        assert!(!built.cpu().nmi_line());

        built.bus().borrow_mut().write_port(0xFEFE, 0x80);
        built.tick(CYCLES_PER_FRAME);
        assert!(built.cpu().nmi_line());
    }

    #[test]
    fn fast_asserts_int_each_scanline_and_slow_does_not() {
        use crate::Cpu;

        let mut built = machine();
        assert!(!built.cpu().int_line());
        built.tick(CYCLES_PER_SCANLINE - 1);
        assert!(!built.cpu().int_line());
        built.tick(1);
        assert!(built.cpu().int_line());
        built.tick(1);
        assert!(!built.cpu().int_line());

        enable_slow(&built);
        built.tick(CYCLES_PER_SCANLINE);
        assert!(!built.cpu().int_line());
        built.tick(CYCLES_PER_FRAME);
        assert!(!built.cpu().int_line());
    }
}
