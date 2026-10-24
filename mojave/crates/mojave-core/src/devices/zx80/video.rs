//! ZX-80 video. 32×24 cells of 8×8 in a 256×192 frame at 50 Hz.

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

/// Guest cycles in one television scanline.
pub const CYCLES_PER_SCANLINE: u32 = 207;

#[derive(Default)]
struct Line {
    elapsed: u32,
    asserted: bool,
}

const I: u8 = 0x0E;
const COLUMNS: u16 = 32;
const ROWS: u16 = 24;
const CELL: u16 = 8;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// Walks the display file and paints `main`. Missing files stay black.
///
/// A scanline pulse asserts INT for one tick so a `HALT` in the display file wakes.
#[derive(Clone, Default)]
pub struct Video {
    line: Rc<RefCell<Line>>,
}

impl Video {
    /// Idle line counter. The interrupt line is low.
    pub fn new() -> Self {
        Self::default()
    }
}

impl Device for Video {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn tick(&mut self, cycles: u32) {
        let mut line = self.line.borrow_mut();
        line.asserted = false;
        line.elapsed = line.elapsed.saturating_add(cycles);
        if line.elapsed >= CYCLES_PER_SCANLINE {
            line.elapsed %= CYCLES_PER_SCANLINE;
            line.asserted = true;
        }
    }

    fn reset(&mut self) {
        *self.line.borrow_mut() = Line {
            elapsed: 0,
            asserted: false,
        };
    }

    fn irq(&self) -> bool {
        self.line.borrow().asserted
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
    use crate::machines::zx80::machine;
    use crate::{Cpu, Machine, ScreenRegistry};

    use super::{BLACK, CLOCK_HZ, CYCLES_PER_FRAME, FRAME_HZ, Video, WHITE};
    use crate::devices::zx80::{D_FILE, HALT};

    const GLYPH_29: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];

    fn shown(file: &[u8]) -> Machine<Box<dyn Cpu>> {
        let mut built = machine();
        built.set_video(Video::new());
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 256, 192);
        let bus = built.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.load(0x0EE8, &GLYPH_29);
            bus.load(0x0E08, &[0xFF; 8]);
            bus.write(D_FILE, 0x10);
            bus.write(D_FILE + 1, 0x40);
            bus.load(0x4010, file);
        }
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
    }

    #[test]
    fn a_missing_display_file_is_a_black_frame() {
        let mut built = machine();
        built.set_video(Video::new());
        let mut screens = ScreenRegistry::new();
        built.request_screen(&mut screens, Some("main"), 256, 192);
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
    fn a_scanline_asserts_int_for_one_tick() {
        use super::CYCLES_PER_SCANLINE;
        use crate::Cpu;

        let mut built = machine();
        assert!(!built.cpu().int_line());
        built.tick(CYCLES_PER_SCANLINE - 1);
        assert!(!built.cpu().int_line());
        built.tick(1);
        assert!(built.cpu().int_line());
        built.tick(1);
        assert!(!built.cpu().int_line());
    }
}
