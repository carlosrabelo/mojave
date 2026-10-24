//! Model I video. 64×16 cells of 6×12, or 32×16 cells of 12×12, in a 384×192 frame.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video as VideoDraw};

use super::glyph;

const COLUMNS: u16 = 64;
const WIDE_COLUMNS: u16 = 32;
const ROWS: u16 = 16;
const CELL_WIDTH: u16 = 6;
const WIDE_CELL_WIDTH: u16 = 12;
const CELL_HEIGHT: u16 = 12;
const VRAM: u16 = 0x3C00;
const PORT_FF: u16 = 0x00FF;
const WIDE_SELECT: u8 = 0x40;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// Redraws video RAM. The RAM itself is a memory device at `0x3C00`.
#[derive(Debug, Default)]
pub struct Video;

impl VideoDraw for Video {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        let mut bus = bus.borrow_mut();
        let wide = (bus.read_port(PORT_FF) & WIDE_SELECT) == 0;
        for row in 0..ROWS {
            if wide {
                for column in 0..WIDE_COLUMNS {
                    let address = VRAM + row * COLUMNS + column * 2;
                    paint_wide(screen, column, row, bus.read(address));
                }
            } else {
                for column in 0..COLUMNS {
                    let address = VRAM + row * COLUMNS + column;
                    paint(screen, column, row, bus.read(address));
                }
            }
        }
    }
}

fn paint(screen: &mut Framebuffer, column: u16, row: u16, code: u8) {
    let origin_x = column * CELL_WIDTH;
    let origin_y = row * CELL_HEIGHT;
    for dy in 0..CELL_HEIGHT {
        for dx in 0..CELL_WIDTH {
            let color = if lit(code, dx, dy) { WHITE } else { BLACK };
            screen.set_pixel(origin_x + dx, origin_y + dy, color);
        }
    }
}

fn paint_wide(screen: &mut Framebuffer, column: u16, row: u16, code: u8) {
    let origin_x = column * WIDE_CELL_WIDTH;
    let origin_y = row * CELL_HEIGHT;
    for dy in 0..CELL_HEIGHT {
        for dx in 0..WIDE_CELL_WIDTH {
            let color = if lit(code, dx / 2, dy) { WHITE } else { BLACK };
            screen.set_pixel(origin_x + dx, origin_y + dy, color);
        }
    }
}

fn lit(code: u8, dx: u16, dy: u16) -> bool {
    if code >= 192 {
        return false;
    }
    if code >= 128 {
        let block_column = u8::try_from(dx / 3).unwrap_or(0);
        let block_row = u8::try_from(dy / 4).unwrap_or(0);
        let bit = block_row * 2 + block_column;
        return (code & (1 << bit)) != 0;
    }
    if dy >= 8 {
        return false;
    }
    let row = glyph::ROWS[usize::from(text_index(code))][usize::from(dy)];
    (row & (1 << (5 - dx))) != 0
}

/// Level I has no bit 6 in video RAM. That bit is the NOR of bits 5 and 7.
fn text_index(code: u8) -> u8 {
    let bit6 = u8::from((code & 0x20) == 0) << 6;
    (code & 0xBF) | bit6
}

#[cfg(test)]
mod tests {
    use crate::framebuffer::Framebuffer;
    use crate::{Cpu, Machine, Memory, ScreenRegistry, Z80};

    use super::Video;

    fn shown() -> (Machine<Box<dyn Cpu>>, Framebuffer) {
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .attach_device(0x3C00, 0x4000, Memory::new(0x400, false))
            .unwrap();
        machine.set_video(Video);
        let mut screens = ScreenRegistry::new();
        machine.request_screen(&mut screens, Some("main"), 384, 192);
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine.bus().borrow_mut().write(0x3C01, 0x81);
        machine.bus().borrow_mut().write(0x3C02, 0xC0);
        machine.bus().borrow_mut().write(0x3C03, 0x61);
        machine.bus().borrow_mut().write(0x3C04, 0x21);
        machine.refresh();
        let screen = machine.screen().unwrap().borrow().clone();
        (machine, screen)
    }

    #[test]
    fn a_vram_byte_paints_its_cell() {
        let (_machine, screen) = shown();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(0, 1), 0xFF00_0000);
        assert_eq!(screen.get_pixel(1, 5), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(3, 8), 0xFF00_0000);
        assert_eq!(screen.get_pixel(6, 0), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(9, 0), 0xFF00_0000);
        assert_eq!(screen.get_pixel(6, 4), 0xFF00_0000);
        assert_eq!(screen.get_pixel(12, 0), 0xFF00_0000);
        assert_eq!(screen.get_pixel(18, 0), screen.get_pixel(24, 0));
        assert_eq!(screen.get_pixel(19, 1), screen.get_pixel(25, 1));
    }
}
