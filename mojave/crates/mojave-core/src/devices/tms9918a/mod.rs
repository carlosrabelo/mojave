//! TMS9918A. VRAM, registers, status, frame interrupt, and mode paint.

mod video;

use crate::Device;

const VRAM_LEN: usize = 0x4000;
const REG_COUNT: usize = 8;

const REG0_M3: u8 = 0x02;
const REG1_MAG: u8 = 0x01;
const REG1_SIZE: u8 = 0x02;
const REG1_M2: u8 = 0x08;
const REG1_M1: u8 = 0x10;
const REG1_IRQ: u8 = 0x20;
const REG1_BLANK: u8 = 0x40;

const STATUS_FRAME: u8 = 0x80;
const STATUS_FIFTH: u8 = 0x40;
const STATUS_COINC: u8 = 0x20;

/// TMS9918A. Device address 0 is the data port; 1 is the command port.
#[derive(Clone)]
pub struct Tms9918a {
    vram: [u8; VRAM_LEN],
    regs: [u8; REG_COUNT],
    address: u16,
    latch: Option<u8>,
    status: u8,
    irq: bool,
}

impl Tms9918a {
    /// VRAM and registers clear, interrupt down.
    pub fn new() -> Self {
        Self {
            vram: [0; VRAM_LEN],
            regs: [0; REG_COUNT],
            address: 0,
            latch: None,
            status: 0,
            irq: false,
        }
    }

    /// Register byte `index` (0..7), or 0 when out of range.
    pub fn register(&self, index: usize) -> u8 {
        self.regs.get(index).copied().unwrap_or(0)
    }

    /// Backdrop colour index from register 7 (low nibble).
    pub fn backdrop(&self) -> u8 {
        self.regs[7] & 0x0F
    }

    /// True while the interrupt pin is high.
    pub fn irq_pin(&self) -> bool {
        self.irq
    }

    /// Frame boundary: set status bit 7 and raise IRQ when register 1 enables it.
    pub fn on_frame(&mut self) {
        self.status |= STATUS_FRAME;
        if self.regs[1] & REG1_IRQ != 0 {
            self.irq = true;
        }
    }

    fn write_command(&mut self, value: u8) {
        match self.latch.take() {
            None => self.latch = Some(value),
            Some(low) => {
                if value & 0x80 != 0 {
                    let reg = usize::from(value & 0x07);
                    self.regs[reg] = low;
                } else {
                    self.address = (u16::from(value & 0x3F) << 8) | u16::from(low);
                    self.address &= 0x3FFF;
                }
            }
        }
    }

    fn read_status(&mut self) -> u8 {
        let value = self.status;
        self.status &= !(STATUS_FRAME | STATUS_FIFTH | STATUS_COINC);
        self.irq = false;
        self.latch = None;
        value
    }

    fn write_data(&mut self, value: u8) {
        self.latch = None;
        let index = usize::from(self.address & 0x3FFF);
        self.vram[index] = value;
        self.address = self.address.wrapping_add(1) & 0x3FFF;
    }

    fn read_data(&mut self) -> u8 {
        self.latch = None;
        let index = usize::from(self.address & 0x3FFF);
        let value = self.vram[index];
        self.address = self.address.wrapping_add(1) & 0x3FFF;
        value
    }
}

impl Default for Tms9918a {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Tms9918a {
    fn read(&mut self, address: u16) -> u8 {
        match address & 1 {
            0 => self.read_data(),
            _ => self.read_status(),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & 1 {
            0 => self.write_data(value),
            _ => self.write_command(value),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn irq(&self) -> bool {
        self.irq
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{REG1_IRQ, Tms9918a};

    #[test]
    fn a_register_then_vram_write_then_read_returns_that_byte() {
        let mut vdp = Tms9918a::new();
        vdp.write(1, 0xF1);
        vdp.write(1, 0x80 | 7);
        assert_eq!(vdp.register(7), 0xF1);

        vdp.write(1, 0x34);
        vdp.write(1, 0x12);
        vdp.write(0, 0xA5);

        vdp.write(1, 0x34);
        vdp.write(1, 0x12 | 0x40);
        assert_eq!(vdp.read(0), 0xA5);
    }

    #[test]
    fn status_read_clears_bit_7_and_the_irq_pin() {
        let mut vdp = Tms9918a::new();
        vdp.write(1, REG1_IRQ);
        vdp.write(1, 0x80 | 1);
        vdp.on_frame();
        assert_eq!(vdp.read(1) & 0x80, 0x80);
        assert!(!vdp.irq_pin());
        assert_eq!(vdp.read(1) & 0x80, 0);
    }

    #[test]
    fn on_frame_with_interrupt_enabled_raises_the_pin() {
        let mut vdp = Tms9918a::new();
        vdp.write(1, REG1_IRQ);
        vdp.write(1, 0x80 | 1);
        assert!(!vdp.irq());
        vdp.on_frame();
        assert!(vdp.irq());
        assert!(vdp.irq_pin());
    }

    #[test]
    fn on_frame_without_enable_sets_status_but_not_the_pin() {
        let mut vdp = Tms9918a::new();
        vdp.on_frame();
        assert!(!vdp.irq());
        assert_eq!(vdp.read(1) & 0x80, 0x80);
    }
}
