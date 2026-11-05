//! MOS 6569 VIC-II. Register file, raster, IRQ, and a frame-level picture.

mod video;

use std::cell::RefCell;
use std::rc::Rc;

use crate::Device;

const LINE_CYCLES: u32 = 63;
const FRAME_LINES: u16 = 312;
const REG_MASK: u16 = 0x3F;
const IRQ_RASTER: u8 = 0x01;
const IRQ_SPRITE_BG: u8 = 0x02;
const IRQ_SPRITE_SPRITE: u8 = 0x04;
const BANK_LEN: usize = 0x4000;
const COLOR_LEN: usize = 1000;

/// PAL VIC-II. The address is masked with `0x3F`. Picture data comes from the
/// stubbed 16 KiB bank and 1000 color nibbles; the C64 preset wires those later.
#[derive(Clone)]
pub struct VicIi {
    regs: [u8; 64],
    /// Current raster line 0..311.
    raster: u16,
    /// Cycles into the current line.
    cycle: u32,
    /// Nine-bit raster compare (write side of `$D012` / `$D011` bit 7).
    compare: u16,
    /// Interrupt status bits 0–3.
    status: u8,
    bank: Rc<RefCell<[u8; BANK_LEN]>>,
    color: Rc<RefCell<[u8; COLOR_LEN]>>,
}

impl VicIi {
    /// Registers clear, raster 0, IRQ down, bank and color zeroed.
    pub fn new() -> Self {
        Self {
            regs: [0; 64],
            raster: 0,
            cycle: 0,
            compare: 0,
            status: 0,
            bank: Rc::new(RefCell::new([0; BANK_LEN])),
            color: Rc::new(RefCell::new([0; COLOR_LEN])),
        }
    }

    /// Current raster line.
    pub fn raster(&self) -> u16 {
        self.raster
    }

    /// Raster compare latch.
    pub fn compare(&self) -> u16 {
        self.compare
    }

    /// 16 KiB video bank the picture reads. Tests and the C64 preset fill it.
    pub fn bank_mut(&self) -> std::cell::RefMut<'_, [u8; BANK_LEN]> {
        self.bank.borrow_mut()
    }

    /// 1000 color nibbles (low 4 bits). Tests and the C64 preset fill them.
    pub fn color_mut(&self) -> std::cell::RefMut<'_, [u8; COLOR_LEN]> {
        self.color.borrow_mut()
    }

    /// Display window size from row and column select.
    pub fn window_size(&self) -> (u16, u16) {
        let width = if self.regs[0x16] & 0x08 != 0 {
            320
        } else {
            304
        };
        let height = if self.regs[0x11] & 0x08 != 0 {
            200
        } else {
            192
        };
        (width, height)
    }

    fn offset(address: u16) -> usize {
        usize::from(address & REG_MASK)
    }

    fn irq_pending(&self) -> bool {
        self.status & self.regs[0x1A] & 0x0F != 0
    }

    fn check_raster_irq(&mut self) {
        if self.raster == self.compare {
            self.status |= IRQ_RASTER;
        }
    }

    fn read_reg(&mut self, offset: usize) -> u8 {
        match offset {
            0x11 => (self.regs[0x11] & 0x7F) | (((self.raster >> 8) as u8) << 7),
            0x12 => self.raster as u8,
            0x19 => self.status & 0x0F,
            0x1E | 0x1F => {
                let value = self.regs[offset];
                self.regs[offset] = 0;
                value
            }
            _ => self.regs[offset],
        }
    }

    fn write_reg(&mut self, offset: usize, value: u8) {
        match offset {
            0x11 => {
                self.regs[0x11] = value;
                self.compare = (self.compare & 0xFF) | (u16::from(value & 0x80) << 1);
            }
            0x12 => {
                self.compare = (self.compare & 0x100) | u16::from(value);
            }
            0x19 => {
                self.status &= !(value & 0x0F);
            }
            0x1E | 0x1F => {}
            _ => {
                self.regs[offset] = value;
            }
        }
    }
}

impl Default for VicIi {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for VicIi {
    fn read(&mut self, address: u16) -> u8 {
        self.read_reg(Self::offset(address))
    }

    fn write(&mut self, address: u16, value: u8) {
        self.write_reg(Self::offset(address), value);
    }

    fn reset(&mut self) {
        self.regs = [0; 64];
        self.raster = 0;
        self.cycle = 0;
        self.compare = 0;
        self.status = 0;
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.cycle += 1;
            if self.cycle < LINE_CYCLES {
                continue;
            }
            self.cycle = 0;
            self.raster += 1;
            if self.raster >= FRAME_LINES {
                self.raster = 0;
            }
            self.check_raster_irq();
        }
    }

    fn irq(&self) -> bool {
        self.irq_pending()
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{FRAME_LINES, LINE_CYCLES, VicIi};

    #[test]
    fn a_register_written_at_0x20_reads_back_at_0x60() {
        let mut chip = VicIi::new();
        chip.write(0x20, 0x0A);
        assert_eq!(chip.read(0x60), 0x0A);
        assert_eq!(chip.read(0x20), 0x0A);
    }

    #[test]
    fn sixty_three_ticks_advance_the_raster_and_a_frame_wraps_with_irq() {
        let mut chip = VicIi::new();
        chip.write(0x12, 0);
        chip.write(0x11, 0);
        chip.write(0x1A, 0x01);
        assert_eq!(chip.raster(), 0);
        assert!(!chip.irq());

        chip.tick(LINE_CYCLES);
        assert_eq!(chip.raster(), 1);
        assert_eq!(chip.read(0x12), 1);
        assert!(!chip.irq());

        chip.tick(LINE_CYCLES * (u32::from(FRAME_LINES) - 1));
        assert_eq!(chip.raster(), 0);
        assert_eq!(chip.read(0x12), 0);
        assert!(chip.irq());
        assert_eq!(chip.read(0x19) & 0x01, 0x01);

        chip.write(0x19, 0x01);
        assert!(!chip.irq());
        assert_eq!(chip.read(0x19) & 0x01, 0);

        Device::reset(&mut chip);
        assert_eq!(chip.raster(), 0);
        assert!(!chip.irq());
    }

    #[test]
    fn raster_bit_8_appears_on_d011_and_compare_uses_that_write() {
        let mut chip = VicIi::new();
        chip.write(0x12, 0x00);
        chip.write(0x11, 0x80);
        assert_eq!(chip.compare(), 0x100);
        chip.tick(LINE_CYCLES * 256);
        assert_eq!(chip.raster(), 256);
        assert_eq!(chip.read(0x11) & 0x80, 0x80);
        assert_eq!(chip.read(0x12), 0);
    }
}
