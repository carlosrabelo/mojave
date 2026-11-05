//! Master System VDP (315-5124). VRAM, CRAM, control protocol, interrupts, and mode 4.

mod video;

use crate::Device;

const VRAM_LEN: usize = 0x4000;
const CRAM_LEN: usize = 32;
const REG_COUNT: usize = 11;
const CYCLES_PER_LINE: u32 = 228;
const FRAME_LINES: u16 = 262;
const FRAME_IRQ_LINE: u16 = 192;

const CODE_VRAM_READ: u8 = 0;
const CODE_VRAM_WRITE: u8 = 1;
const CODE_REGISTER: u8 = 2;
const CODE_CRAM: u8 = 3;

const REG0_LINE_IRQ: u8 = 0x10;
const REG0_HIDE_LEFT: u8 = 0x20;
const REG1_SPRITE_SIZE: u8 = 0x02;
const REG1_FRAME_IRQ: u8 = 0x20;
const REG1_DISPLAY: u8 = 0x40;

const STATUS_FRAME: u8 = 0x80;
const STATUS_OVERFLOW: u8 = 0x40;
const STATUS_COLLISION: u8 = 0x20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PortTarget {
    Vram,
    Cram,
}

/// NTSC Master System VDP. Device address 0 is the data port; 1 is control.
#[derive(Clone)]
pub struct SmsVdp {
    vram: [u8; VRAM_LEN],
    cram: [u8; CRAM_LEN],
    regs: [u8; REG_COUNT],
    address: u16,
    latch: Option<u8>,
    target: PortTarget,
    status: u8,
    line: u16,
    line_cycle: u32,
    line_counter: u8,
    frame_irq: bool,
    line_irq: bool,
}

impl SmsVdp {
    /// VRAM and CRAM clear, registers clear, interrupts down.
    pub fn new() -> Self {
        Self {
            vram: [0; VRAM_LEN],
            cram: [0; CRAM_LEN],
            regs: [0; REG_COUNT],
            address: 0,
            latch: None,
            target: PortTarget::Vram,
            status: 0,
            line: 0,
            line_cycle: 0,
            line_counter: 0xFF,
            frame_irq: false,
            line_irq: false,
        }
    }

    /// Border color index from register 7 (low 4 bits).
    pub fn border_color(&self) -> u8 {
        self.regs[7] & 0x0F
    }

    /// CRAM entry `index` (6-bit colour), or 0 when out of range.
    pub fn cram(&self, index: usize) -> u8 {
        self.cram.get(index).copied().unwrap_or(0) & 0x3F
    }

    /// True while the frame interrupt pin is high.
    pub fn frame_irq(&self) -> bool {
        self.frame_irq
    }

    /// True while the line interrupt pin is high.
    pub fn line_irq(&self) -> bool {
        self.line_irq
    }

    /// Current scanline 0..261.
    pub fn line(&self) -> u16 {
        self.line
    }

    /// Display enable from register 1 bit 6.
    pub fn display_enabled(&self) -> bool {
        self.regs[1] & REG1_DISPLAY != 0
    }

    fn write_control(&mut self, value: u8) {
        match self.latch.take() {
            None => self.latch = Some(value),
            Some(low) => {
                let code = value >> 6;
                let address = (u16::from(value & 0x3F) << 8) | u16::from(low);
                self.address = address & 0x3FFF;
                match code {
                    CODE_VRAM_READ => {
                        self.target = PortTarget::Vram;
                    }
                    CODE_VRAM_WRITE => {
                        self.target = PortTarget::Vram;
                    }
                    CODE_REGISTER => {
                        let reg = usize::from(value & 0x0F);
                        if reg < REG_COUNT {
                            self.regs[reg] = low;
                        }
                        if reg == 10 {
                            self.line_counter = low;
                        }
                    }
                    CODE_CRAM => {
                        self.target = PortTarget::Cram;
                        self.address = address & 0x1F;
                    }
                    _ => {}
                }
            }
        }
    }

    fn read_status(&mut self) -> u8 {
        let value = self.status;
        self.status &= !(STATUS_FRAME | STATUS_OVERFLOW | STATUS_COLLISION);
        self.frame_irq = false;
        self.line_irq = false;
        self.latch = None;
        value
    }

    fn write_data(&mut self, value: u8) {
        self.latch = None;
        match self.target {
            PortTarget::Vram => {
                let index = usize::from(self.address & 0x3FFF);
                self.vram[index] = value;
                self.address = self.address.wrapping_add(1) & 0x3FFF;
            }
            PortTarget::Cram => {
                let index = usize::from(self.address & 0x1F);
                self.cram[index] = value & 0x3F;
                self.address = self.address.wrapping_add(1) & 0x1F;
            }
        }
    }

    fn read_data(&mut self) -> u8 {
        self.latch = None;
        let index = usize::from(self.address & 0x3FFF);
        let value = self.vram[index];
        self.address = self.address.wrapping_add(1) & 0x3FFF;
        self.target = PortTarget::Vram;
        value
    }

    fn end_of_line(&mut self) {
        // Line counter: decrement once per line; underflow to 0xFF reloads and may IRQ.
        let next = self.line_counter.wrapping_sub(1);
        if self.line_counter == 0 {
            self.line_counter = self.regs[10];
            if self.regs[0] & REG0_LINE_IRQ != 0 {
                self.line_irq = true;
            }
        } else {
            self.line_counter = next;
        }

        self.line = self.line.wrapping_add(1);
        if self.line >= FRAME_LINES {
            self.line = 0;
        }
        if self.line == FRAME_IRQ_LINE && self.regs[1] & REG1_FRAME_IRQ != 0 {
            self.status |= STATUS_FRAME;
            self.frame_irq = true;
        }
    }
}

impl Default for SmsVdp {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for SmsVdp {
    fn read(&mut self, address: u16) -> u8 {
        match address & 1 {
            0 => self.read_data(),
            _ => self.read_status(),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & 1 {
            0 => self.write_data(value),
            _ => self.write_control(value),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.line_cycle += 1;
            if self.line_cycle >= CYCLES_PER_LINE {
                self.line_cycle = 0;
                self.end_of_line();
            }
        }
    }

    fn irq(&self) -> bool {
        self.frame_irq || self.line_irq
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{CYCLES_PER_LINE, FRAME_IRQ_LINE, REG1_FRAME_IRQ, SmsVdp};

    #[test]
    fn control_code_1_then_0_round_trips_a_vram_byte() {
        let mut vdp = SmsVdp::new();
        vdp.write(1, 0x55); // low address
        vdp.write(1, 0x40 | 0x12); // code 1, high = 0x12 → address 0x1255
        vdp.write(0, 0xA5);
        vdp.write(1, 0x55);
        vdp.write(1, 0x12); // code 0, same address
        assert_eq!(vdp.read(0), 0xA5);
    }

    #[test]
    fn code_2_latches_register_7_as_border_color() {
        let mut vdp = SmsVdp::new();
        vdp.write(1, 0x0B); // value
        vdp.write(1, 0x80 | 7); // code 2, register 7
        assert_eq!(vdp.border_color(), 0x0B);
    }

    #[test]
    fn code_3_then_data_writes_cram() {
        let mut vdp = SmsVdp::new();
        vdp.write(1, 0x04);
        vdp.write(1, 0xC0); // code 3, CRAM index 4
        vdp.write(0, 0x2A);
        assert_eq!(vdp.cram(4), 0x2A);
    }

    #[test]
    fn frame_irq_rises_at_line_192_and_status_clears_it() {
        let mut vdp = SmsVdp::new();
        vdp.write(1, REG1_FRAME_IRQ);
        vdp.write(1, 0x80 | 1); // enable frame IRQ in register 1
        // Reach the start of line 192: 192 line boundaries.
        let cycles = u32::from(FRAME_IRQ_LINE) * CYCLES_PER_LINE;
        vdp.tick(cycles);
        assert_eq!(vdp.line(), FRAME_IRQ_LINE);
        assert!(vdp.frame_irq());
        assert!(vdp.irq());
        let status = vdp.read(1);
        assert_eq!(status & 0x80, 0x80);
        assert!(!vdp.frame_irq());
        assert!(!vdp.irq());
    }

    #[test]
    fn line_irq_fires_when_the_counter_underflows() {
        let mut vdp = SmsVdp::new();
        vdp.write(1, 0x00); // reload 0
        vdp.write(1, 0x80 | 10);
        vdp.write(1, 0x10); // enable line IRQ
        vdp.write(1, 0x80);
        // Counter starts at 0 after reg 10 write. First end-of-line underflows.
        vdp.tick(CYCLES_PER_LINE);
        assert!(vdp.line_irq());
        assert!(vdp.irq());
        let _ = vdp.read(1);
        assert!(!vdp.line_irq());
    }
}
