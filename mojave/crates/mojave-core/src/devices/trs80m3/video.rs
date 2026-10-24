//! Model III video. 64×16 cells of 8×12, or 32×16 cells of 16×12, in a 512×192 frame.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video as VideoDraw};

use super::glyph;
use super::Ports;

const COLUMNS: u16 = 64;
const WIDE_COLUMNS: u16 = 32;
const ROWS: u16 = 16;
const CELL_WIDTH: u16 = 8;
const WIDE_CELL_WIDTH: u16 = 16;
const CELL_HEIGHT: u16 = 12;
const VRAM: u16 = 0x3C00;
const WIDE_SELECT: u8 = 0x04;
const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// Redraws video RAM. The RAM itself is a memory device at `0x3C00`.
///
/// Port `0xEC` bit 2 selects 32 double-width cells. The video reads that bit
/// from the shared ports latch; a port read of `0xEC` is `0xFF` and would
/// always look selected.
pub struct Video {
    ports: Ports,
}

impl Video {
    /// 64-column until a write sets port `0xEC` bit 2.
    pub fn new(ports: Ports) -> Self {
        Self { ports }
    }
}

impl Default for Video {
    fn default() -> Self {
        Self::new(Ports::new())
    }
}

impl VideoDraw for Video {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        let mut bus = bus.borrow_mut();
        let wide = self.ports.control() & WIDE_SELECT != 0;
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
        let block_column = u8::try_from(dx / 4).unwrap_or(0);
        let block_row = u8::try_from(dy / 4).unwrap_or(0);
        let bit = block_row * 2 + block_column;
        return (code & (1 << bit)) != 0;
    }
    let row = glyph::ROWS[usize::from(code)][usize::from(dy)];
    (row & (1 << (7 - dx))) != 0
}

#[cfg(test)]
mod tests {
    use crate::framebuffer::Framebuffer;
    use crate::{Cpu, Machine, Memory, ScreenRegistry, Z80};

    use super::Video;
    use crate::devices::trs80m3::Ports;

    fn shown() -> (Machine<Box<dyn Cpu>>, Framebuffer) {
        let mut machine = wired();
        let mut screens = ScreenRegistry::new();
        machine.request_screen(&mut screens, Some("main"), 512, 192);
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine.bus().borrow_mut().write(0x3C01, 0x81);
        machine.bus().borrow_mut().write(0x3C02, 0xC0);
        machine.bus().borrow_mut().write(0x3C03, 0x61);
        machine.refresh();
        let screen = machine.screen().unwrap().borrow().clone();
        (machine, screen)
    }

    fn wired() -> Machine<Box<dyn Cpu>> {
        let ports = Ports::new();
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .attach_device(0x3C00, 0x4000, Memory::new(0x400, false))
            .unwrap();
        machine.set_video(Video::new(ports.clone()));
        machine
            .bus()
            .borrow_mut()
            .attach_port(0x00E0, 0x00F0, true, ports.clone())
            .unwrap();
        machine.add_owned_device(ports);
        machine
    }

    #[test]
    fn a_vram_byte_paints_its_cell() {
        let (_machine, screen) = shown();
        assert_eq!(screen.get_pixel(3, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(0, 1), 0xFF00_0000);
        assert_eq!(screen.get_pixel(1, 5), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(3, 8), 0xFF00_0000);
        assert_eq!(screen.get_pixel(8, 0), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(12, 0), 0xFF00_0000);
        assert_eq!(screen.get_pixel(8, 4), 0xFF00_0000);
        assert_eq!(screen.get_pixel(16, 0), 0xFF00_0000);
        assert_ne!(screen.get_pixel(3, 1), screen.get_pixel(27, 1));
        assert_ne!(screen.get_pixel(1, 5), screen.get_pixel(25, 5));
    }

    #[test]
    fn sixty_four_column_blocks_are_a_128_by_48_grid() {
        let (_machine, screen) = shown();
        assert_eq!(screen.get_pixel(0, 0), 0xFF00_0000);
        assert_eq!(screen.get_pixel(8, 0), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(11, 3), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(12, 0), 0xFF00_0000);
    }

    #[test]
    fn thirty_two_column_doubles_even_cells_and_blocks_are_64_by_48() {
        let mut machine = wired();
        let mut screens = ScreenRegistry::new();
        machine.request_screen(&mut screens, Some("main"), 512, 192);
        machine.bus().borrow_mut().write(0x3C00, 0x41);
        machine.bus().borrow_mut().write(0x3C01, 0x81);
        machine.bus().borrow_mut().write_port(0x00EC, 0x04);
        machine.refresh();
        let screen = machine.screen().unwrap().borrow().clone();
        assert_eq!(screen.get_pixel(6, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(7, 1), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(3, 1), 0xFF00_0000);
        assert_eq!(screen.get_pixel(8, 0), 0xFF00_0000);
        machine.bus().borrow_mut().write(0x3C00, 0x81);
        machine.refresh();
        let screen = machine.screen().unwrap().borrow().clone();
        assert_eq!(screen.get_pixel(0, 0), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(7, 0), 0xFFFF_FFFF);
        assert_eq!(screen.get_pixel(8, 0), 0xFF00_0000);
    }
}
