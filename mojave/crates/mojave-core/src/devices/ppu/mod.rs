//! NTSC 2C02 PPU. Registers, OAM, palette, VRAM buffer, vblank, NMI, and frame paint.

mod video;

use std::cell::RefCell;
use std::rc::Rc;

use crate::Device;

const REG_MASK: u16 = 0x07;
const DOTS_PER_CPU: u32 = 3;
const LINE_DOTS: u32 = 341;
const FRAME_LINES: u16 = 262;
pub(crate) const VRAM_LEN: usize = 0x4000;
const OAM_LEN: usize = 256;
const PALETTE_LEN: usize = 32;

const CTRL_INC32: u8 = 0x04;
const CTRL_NMI: u8 = 0x80;
pub(crate) const STATUS_OVERFLOW: u8 = 0x20;
pub(crate) const STATUS_SPRITE0: u8 = 0x40;
const STATUS_VBLANK: u8 = 0x80;

/// How `$2000`–`$2FFF` fold onto 2 KiB of CIRAM. `Flat` keeps the stub window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NametableMirror {
    /// Four distinct 1 KiB tables (unit tests and an empty slot).
    #[default]
    Flat,
    /// `$2000`=`$2400`, `$2800`=`$2C00`.
    Horizontal,
    /// `$2000`=`$2800`, `$2400`=`$2C00`.
    Vertical,
}

/// Map a PPU bus address through nametable mirroring. Pattern and palette pass through.
pub(crate) fn map_ppu_addr(address: u16, mirror: NametableMirror) -> u16 {
    let addr = address & 0x3FFF;
    if !(0x2000..0x3F00).contains(&addr) {
        return addr;
    }
    let a = if addr >= 0x3000 { addr - 0x1000 } else { addr };
    match mirror {
        NametableMirror::Flat => a,
        NametableMirror::Horizontal => 0x2000 | ((a & 0x800) >> 1) | (a & 0x3FF),
        NametableMirror::Vertical => 0x2000 | (a & 0x400) | (a & 0x3FF),
    }
}

/// NTSC 2C02. Offsets are masked with `0x07`. Pattern and nametable bytes come
/// from the 16 KiB VRAM window; the NES preset fills CHR and sets mirroring.
#[derive(Clone)]
pub struct Ppu {
    ctrl: u8,
    mask: u8,
    status: u8,
    oam_addr: u8,
    oam: [u8; OAM_LEN],
    palette: [u8; PALETTE_LEN],
    /// Write toggle shared by PPUSCROLL and PPUADDR.
    write_toggle: bool,
    /// Temporary VRAM address (loopy t).
    t: u16,
    /// Current VRAM address (loopy v).
    v: u16,
    /// Fine X scroll (loopy x).
    fine_x: u8,
    read_buffer: u8,
    /// Dot within the current line 0..340.
    dot: u32,
    /// Scanline 0..261.
    scanline: u16,
    /// NMI output pin.
    nmi_line: bool,
    vram: Rc<RefCell<[u8; VRAM_LEN]>>,
    nametable_mirror: NametableMirror,
    /// When false, pattern-table writes are ignored (CHR ROM).
    chr_writable: bool,
}

impl Ppu {
    /// Registers clear, scanline 0, NMI down, VRAM zeroed.
    pub fn new() -> Self {
        Self {
            ctrl: 0,
            mask: 0,
            status: 0,
            oam_addr: 0,
            oam: [0; OAM_LEN],
            palette: [0; PALETTE_LEN],
            write_toggle: false,
            t: 0,
            v: 0,
            fine_x: 0,
            read_buffer: 0,
            dot: 0,
            scanline: 0,
            nmi_line: false,
            vram: Rc::new(RefCell::new([0; VRAM_LEN])),
            nametable_mirror: NametableMirror::Flat,
            chr_writable: true,
        }
    }

    /// Horizontal or vertical CIRAM mirroring from the cartridge header.
    pub fn set_nametable_mirroring(&mut self, vertical: bool) {
        self.nametable_mirror = if vertical {
            NametableMirror::Vertical
        } else {
            NametableMirror::Horizontal
        };
    }

    /// Allow or ignore pattern-table writes (CHR RAM vs CHR ROM).
    pub fn set_chr_writable(&mut self, writable: bool) {
        self.chr_writable = writable;
    }

    /// Current nametable mirror mode (for paint).
    pub(crate) fn nametable_mirror(&self) -> NametableMirror {
        self.nametable_mirror
    }

    /// Replace OAM from a CPU-page DMA (`$4014`).
    pub fn load_oam(&mut self, bytes: &[u8; OAM_LEN]) {
        self.oam = *bytes;
        self.oam_addr = 0;
    }

    /// Current scanline.
    pub fn scanline(&self) -> u16 {
        self.scanline
    }

    /// Dot within the current line.
    pub fn dot(&self) -> u32 {
        self.dot
    }

    /// 16 KiB VRAM window the chip reads and writes. Tests fill it.
    pub fn vram_mut(&self) -> std::cell::RefMut<'_, [u8; VRAM_LEN]> {
        self.vram.borrow_mut()
    }

    /// Palette RAM (32 bytes, with hardware mirrors applied on access).
    pub fn palette(&self) -> &[u8; PALETTE_LEN] {
        &self.palette
    }

    /// OAM contents.
    pub fn oam(&self) -> &[u8; OAM_LEN] {
        &self.oam
    }

    /// PPUSTATUS bits currently latched (for tests).
    pub fn status_bits(&self) -> u8 {
        self.status & 0xE0
    }

    fn vram_addr(&self) -> u16 {
        self.v & 0x3FFF
    }

    fn increment_v(&mut self) {
        let step = if self.ctrl & CTRL_INC32 != 0 { 32 } else { 1 };
        self.v = self.v.wrapping_add(step) & 0x7FFF;
    }

    fn palette_index(address: u16) -> usize {
        let mut index = usize::from(address & 0x1F);
        // $3F10/$3F14/$3F18/$3F1C mirror $3F00/$3F04/$3F08/$3F0C.
        if index & 0x13 == 0x10 {
            index &= !0x10;
        }
        index
    }

    fn is_palette(address: u16) -> bool {
        address & 0x3FFF >= 0x3F00
    }

    fn read_vram(&self, address: u16) -> u8 {
        let addr = address & 0x3FFF;
        if Self::is_palette(addr) {
            self.palette[Self::palette_index(addr)]
        } else {
            let mapped = map_ppu_addr(addr, self.nametable_mirror);
            self.vram.borrow()[usize::from(mapped)]
        }
    }

    fn write_vram(&mut self, address: u16, value: u8) {
        let addr = address & 0x3FFF;
        if Self::is_palette(addr) {
            self.palette[Self::palette_index(addr)] = value & 0x3F;
        } else if addr < 0x2000 && !self.chr_writable {
            // CHR ROM.
        } else {
            let mapped = map_ppu_addr(addr, self.nametable_mirror);
            self.vram.borrow_mut()[usize::from(mapped)] = value;
        }
    }

    fn raise_nmi_if_enabled(&mut self) {
        if self.ctrl & CTRL_NMI != 0 && self.status & STATUS_VBLANK != 0 {
            self.nmi_line = true;
        }
    }

    fn clear_nmi_if_needed(&mut self) {
        if self.status & STATUS_VBLANK == 0 || self.ctrl & CTRL_NMI == 0 {
            self.nmi_line = false;
        }
    }

    fn advance_dot(&mut self) {
        self.dot += 1;
        if self.dot >= LINE_DOTS {
            self.dot = 0;
            self.scanline += 1;
            if self.scanline >= FRAME_LINES {
                self.scanline = 0;
            }
        }
        if self.scanline == 241 && self.dot == 1 {
            self.status |= STATUS_VBLANK;
            self.raise_nmi_if_enabled();
        }
        if self.scanline == 261 && self.dot == 1 {
            self.status &= !(STATUS_VBLANK | STATUS_SPRITE0 | STATUS_OVERFLOW);
            self.nmi_line = false;
        }
    }

    fn read_status(&mut self) -> u8 {
        let value = self.status & 0xE0;
        self.status &= !STATUS_VBLANK;
        self.write_toggle = false;
        self.clear_nmi_if_needed();
        value
    }

    fn write_ctrl(&mut self, value: u8) {
        let was = self.ctrl;
        self.ctrl = value;
        self.t = (self.t & !0x0C00) | (u16::from(value & 0x03) << 10);
        if value & CTRL_NMI != 0 && was & CTRL_NMI == 0 && self.status & STATUS_VBLANK != 0 {
            self.nmi_line = true;
        }
        self.clear_nmi_if_needed();
    }

    fn write_scroll(&mut self, value: u8) {
        if !self.write_toggle {
            self.fine_x = value & 0x07;
            self.t = (self.t & !0x001F) | u16::from(value >> 3);
            self.write_toggle = true;
        } else {
            self.t = (self.t & !0x7000) | (u16::from(value & 0x07) << 12);
            self.t = (self.t & !0x03E0) | (u16::from(value & 0xF8) << 2);
            self.write_toggle = false;
        }
    }

    fn write_addr(&mut self, value: u8) {
        if !self.write_toggle {
            self.t = (self.t & !0x7F00) | (u16::from(value & 0x3F) << 8);
            self.write_toggle = true;
        } else {
            self.t = (self.t & !0x00FF) | u16::from(value);
            self.v = self.t;
            self.write_toggle = false;
        }
    }

    fn read_data(&mut self) -> u8 {
        let addr = self.vram_addr();
        let value = if Self::is_palette(addr) {
            let direct = self.read_vram(addr);
            self.read_buffer = self.vram.borrow()[usize::from(addr & 0x2FFF)];
            direct
        } else {
            let buffered = self.read_buffer;
            self.read_buffer = self.read_vram(addr);
            buffered
        };
        self.increment_v();
        value
    }

    fn write_data(&mut self, value: u8) {
        let addr = self.vram_addr();
        self.write_vram(addr, value);
        self.increment_v();
    }
}

impl Default for Ppu {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Ppu {
    fn read(&mut self, address: u16) -> u8 {
        match address & REG_MASK {
            0 | 1 | 3 | 5 | 6 => 0,
            2 => self.read_status(),
            4 => self.oam[usize::from(self.oam_addr)],
            7 => self.read_data(),
            _ => 0,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & REG_MASK {
            0 => self.write_ctrl(value),
            1 => self.mask = value,
            2 => {}
            3 => self.oam_addr = value,
            4 => {
                self.oam[usize::from(self.oam_addr)] = value;
                self.oam_addr = self.oam_addr.wrapping_add(1);
            }
            5 => self.write_scroll(value),
            6 => self.write_addr(value),
            7 => self.write_data(value),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.ctrl = 0;
        self.mask = 0;
        self.status = 0;
        self.oam_addr = 0;
        self.write_toggle = false;
        self.t = 0;
        self.v = 0;
        self.fine_x = 0;
        self.read_buffer = 0;
        self.dot = 0;
        self.scanline = 0;
        self.nmi_line = false;
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            for _ in 0..DOTS_PER_CPU {
                self.advance_dot();
            }
        }
    }

    fn nmi(&self) -> bool {
        self.nmi_line
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{LINE_DOTS, Ppu, STATUS_VBLANK};

    #[test]
    fn two_addr_writes_and_data_round_trip_through_the_buffer() {
        let mut ppu = Ppu::new();
        ppu.vram_mut()[0x2000] = 0x00;
        ppu.write(6, 0x20);
        ppu.write(6, 0x00);
        ppu.write(7, 0x5A);
        assert_eq!(ppu.vram_mut()[0x2000], 0x5A);

        ppu.write(6, 0x20);
        ppu.write(6, 0x00);
        // First read fills the buffer; second returns the stored byte.
        let _ = ppu.read(7);
        assert_eq!(ppu.read(7), 0x5A);
    }

    #[test]
    fn palette_reads_bypass_the_buffer_and_mirrors_apply() {
        let mut ppu = Ppu::new();
        ppu.write(6, 0x3F);
        ppu.write(6, 0x00);
        ppu.write(7, 0x0F);
        ppu.write(6, 0x3F);
        ppu.write(6, 0x10);
        assert_eq!(ppu.read(7), 0x0F);
        assert_eq!(ppu.palette()[0], 0x0F);
    }

    #[test]
    fn reading_status_clears_vblank_and_nmi_follows_enable() {
        let mut ppu = Ppu::new();
        // Reach line 241 dot 1: (241 * 341 + 1) PPU dots / 3 CPU cycles.
        // 241 lines * 341 dots + 1, rounded up to a whole CPU cycle (3 dots).
        let cycles = (241 * LINE_DOTS + 1).div_ceil(3);
        ppu.write(0, 0x80);
        ppu.tick(cycles);
        assert_eq!(ppu.scanline(), 241);
        assert!(ppu.nmi());
        let status = ppu.read(2);
        assert_eq!(status & STATUS_VBLANK, STATUS_VBLANK);
        assert!(!ppu.nmi());
        assert_eq!(ppu.read(2) & STATUS_VBLANK, 0);
    }

    #[test]
    fn enabling_nmi_while_vblank_is_set_raises_the_pin() {
        let mut ppu = Ppu::new();
        ppu.tick((241 * LINE_DOTS + 1).div_ceil(3));
        assert!(!ppu.nmi());
        ppu.write(0, 0x80);
        assert!(ppu.nmi());
        ppu.write(0, 0x00);
        assert!(!ppu.nmi());
    }

    #[test]
    fn oam_write_increments_the_address() {
        let mut ppu = Ppu::new();
        ppu.write(3, 0x10);
        ppu.write(4, 0xAB);
        ppu.write(4, 0xCD);
        assert_eq!(ppu.oam()[0x10], 0xAB);
        assert_eq!(ppu.oam()[0x11], 0xCD);
    }

    #[test]
    fn ctrl_bit_2_increments_vram_by_32() {
        let mut ppu = Ppu::new();
        ppu.write(0, 0x04);
        ppu.write(6, 0x20);
        ppu.write(6, 0x00);
        ppu.write(7, 0x11);
        ppu.write(7, 0x22);
        assert_eq!(ppu.vram_mut()[0x2000], 0x11);
        assert_eq!(ppu.vram_mut()[0x2020], 0x22);
    }
}
