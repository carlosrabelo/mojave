//! ZX Spectrum ULA video. Bitmap, attributes, and border into 352×296 at 50 Hz.

use std::cell::RefCell;
use std::rc::Rc;

use crate::framebuffer::Framebuffer;
use crate::{Device, SharedBus, Video as VideoDraw};

use super::CYCLES_PER_FRAME;

const PAPER_W: u16 = 256;
const PAPER_H: u16 = 192;
const BORDER_L: u16 = 48;
const BORDER_T: u16 = 48;
const BITMAP: u16 = 0x4000;
const ATTRS: u16 = 0x5800;

/// Spectrum palette as `0xAABBGGRR`. Index 0–7 normal, 8–15 bright.
const PALETTE: [u32; 16] = [
    0xFF00_0000, // black
    0xFFD7_0000, // blue
    0xFF00_00D7, // red
    0xFFD7_00D7, // magenta
    0xFF00_D700, // green
    0xFFD7_D700, // cyan
    0xFF00_D7D7, // yellow
    0xFFD7_D7D7, // white
    0xFF00_0000, // bright black
    0xFFFF_0000, // bright blue
    0xFF00_00FF, // bright red
    0xFFFF_00FF, // bright magenta
    0xFF00_FF00, // bright green
    0xFFFF_FF00, // bright cyan
    0xFF00_FFFF, // bright yellow
    0xFFFF_FFFF, // bright white
];

#[derive(Default)]
struct State {
    border: u8,
    frame: u32,
    elapsed: u32,
    irq: bool,
}

/// Shared ULA latch. Port `0xFE` writes the border; video paints it.
/// Maskable INT pulses once per frame so the ROM can leave the copyright screen.
#[derive(Clone, Default)]
pub struct Ula {
    state: Rc<RefCell<State>>,
}

impl Ula {
    /// Idle border colour 0 (black). Flash phase starts clear.
    pub fn new() -> Self {
        Self::default()
    }

    /// Bits 0–2 of the last border write.
    pub fn border(&self) -> u8 {
        self.state.borrow().border & 0x07
    }

    /// Store the border colour from a port `0xFE` write.
    pub fn set_border(&self, value: u8) {
        self.state.borrow_mut().border = value & 0x07;
    }

    fn flash_on(&self) -> bool {
        let frame = self.state.borrow().frame;
        (frame / 16) % 2 == 1
    }

    fn advance_frame(&self) {
        let mut state = self.state.borrow_mut();
        state.frame = state.frame.wrapping_add(1);
    }

    fn tick(&self, cycles: u32) {
        let mut state = self.state.borrow_mut();
        state.irq = false;
        state.elapsed = state.elapsed.saturating_add(cycles);
        if state.elapsed >= CYCLES_PER_FRAME {
            state.elapsed %= CYCLES_PER_FRAME;
            state.irq = true;
        }
    }

    fn irq(&self) -> bool {
        self.state.borrow().irq
    }

    fn reset(&self) {
        *self.state.borrow_mut() = State::default();
    }
}

/// Paints paper and border from guest RAM into screen `main`.
#[derive(Clone, Default)]
pub struct Video {
    ula: Ula,
}

impl Video {
    /// Shared `ula` for border colour and flash timing.
    pub fn new(ula: Ula) -> Self {
        Self { ula }
    }

    /// The ULA latch this painter reads.
    pub fn ula(&self) -> Ula {
        self.ula.clone()
    }
}

impl Device for Video {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn tick(&mut self, cycles: u32) {
        self.ula.tick(cycles);
    }

    fn reset(&mut self) {
        self.ula.reset();
    }

    fn irq(&self) -> bool {
        self.ula.irq()
    }
}

impl VideoDraw for Video {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        let border = colour(self.ula.border(), false);
        screen.fill(border);

        let flash = self.ula.flash_on();
        let mut bus = bus.borrow_mut();
        for py in 0..PAPER_H {
            for px in 0..PAPER_W {
                let attr = bus.read(ATTRS + (py / 8) * 32 + (px / 8));
                let ink = attr & 0x07;
                let paper = (attr >> 3) & 0x07;
                let bright = attr & 0x40 != 0;
                let (ink, paper) = if attr & 0x80 != 0 && flash {
                    (paper, ink)
                } else {
                    (ink, paper)
                };
                let addr = bitmap_addr(px, py);
                let byte = bus.read(addr);
                let bit = 7 - (px & 7);
                let on = byte & (1 << bit) != 0;
                let color = if on {
                    colour(ink, bright)
                } else {
                    colour(paper, bright)
                };
                screen.set_pixel(BORDER_L + px, BORDER_T + py, color);
            }
        }
        self.ula.advance_frame();
    }
}

fn bitmap_addr(x: u16, y: u16) -> u16 {
    BITMAP + ((y & 0xC0) << 5) + ((y & 0x07) << 8) + ((y & 0x38) << 2) + (x >> 3)
}

fn colour(index: u8, bright: bool) -> u32 {
    let base = usize::from(index & 0x07);
    let offset = if bright { 8 } else { 0 };
    PALETTE[base + offset]
}

#[cfg(test)]
mod tests {
    use crate::{Cpu, Machine, Memory, ScreenRegistry, Z80};

    use super::super::CYCLES_PER_FRAME;
    use super::{BORDER_L, BORDER_T, PALETTE, Ula, Video, bitmap_addr};

    #[test]
    fn a_bitmap_byte_and_attribute_paint_a_solid_cell() {
        let ula = Ula::new();
        let video = Video::new(ula.clone());
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine.set_screen_size(352, 296);
        machine
            .attach_device(0x4000, 0, Memory::new(0xC000, false))
            .unwrap();
        machine.set_video(video.clone());
        machine.add_owned_device(video);

        let mut screens = ScreenRegistry::new();
        machine.request_screen(&mut screens, Some("main"), 352, 296);
        // Fill character cell (0,0): eight rows of 0xFF at the Spectrum address for y=0..7, x=0.
        for y in 0..8u16 {
            machine.bus().borrow_mut().write(bitmap_addr(0, y), 0xFF);
        }
        // Ink white (7), paper black (0), bright.
        machine.bus().borrow_mut().write(0x5800, 0x47);
        machine.refresh();

        let screen = machine.screen().unwrap();
        let screen = screen.borrow();
        let white = PALETTE[15];
        let black = PALETTE[0];
        assert_eq!(screen.get_pixel(BORDER_L, BORDER_T), white);
        assert_eq!(screen.get_pixel(BORDER_L + 7, BORDER_T + 7), white);
        assert_eq!(screen.get_pixel(BORDER_L + 8, BORDER_T), black);
        assert_eq!(screen.get_pixel(0, 0), black);
        ula.set_border(1);
        drop(screen);
        machine.refresh();
        let screen = machine.screen().unwrap();
        assert_eq!(screen.borrow().get_pixel(0, 0), PALETTE[1]);
    }

    #[test]
    fn a_frame_of_ticks_asserts_maskable_int() {
        use crate::Device;

        let ula = Ula::new();
        let mut video = Video::new(ula);
        assert!(!video.irq());
        video.tick(CYCLES_PER_FRAME - 1);
        assert!(!video.irq());
        video.tick(1);
        assert!(video.irq());
        video.tick(1);
        assert!(!video.irq());
    }

    #[test]
    fn flash_swaps_ink_and_paper_every_sixteen_frames() {
        let ula = Ula::new();
        let video = Video::new(ula);
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine.set_screen_size(352, 296);
        machine
            .attach_device(0x4000, 0, Memory::new(0xC000, false))
            .unwrap();
        machine.set_video(video.clone());
        machine.add_owned_device(video);
        let mut screens = ScreenRegistry::new();
        machine.request_screen(&mut screens, Some("main"), 352, 296);
        machine.bus().borrow_mut().write(bitmap_addr(0, 0), 0x80);
        // Ink blue (1), paper red (2), flash.
        machine.bus().borrow_mut().write(0x5800, 0x91);
        machine.refresh();
        {
            let screen = machine.screen().unwrap();
            assert_eq!(screen.borrow().get_pixel(BORDER_L, BORDER_T), PALETTE[1]);
        }
        for _ in 0..15 {
            machine.refresh();
        }
        machine.refresh();
        let screen = machine.screen().unwrap();
        assert_eq!(screen.borrow().get_pixel(BORDER_L, BORDER_T), PALETTE[2]);
    }
}
