//! Frame-level NES PPU picture: background, sprites, overflow, and sprite 0 hit.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video};

use super::{Ppu, STATUS_OVERFLOW, STATUS_SPRITE0, VRAM_LEN, map_ppu_addr};

const SCREEN_W: u16 = 256;
const SCREEN_H: u16 = 240;

const MASK_LEFT_BG: u8 = 0x02;
const MASK_LEFT_SP: u8 = 0x04;
const MASK_BG: u8 = 0x08;
const MASK_SP: u8 = 0x10;
const MASK_GREY: u8 = 0x01;

const CTRL_SPRITE_TABLE: u8 = 0x08;
const CTRL_BG_TABLE: u8 = 0x10;
const CTRL_TALL: u8 = 0x20;

/// NTSC 2C02 master palette as `0xAABBGGRR`.
const NES_PALETTE: [u32; 64] = [
    0xFF66_6666,
    0xFF88_2A00,
    0xFFA7_1208,
    0xFFA7_001F,
    0xFF7E_0040,
    0xFF40_0040,
    0xFF00_0040,
    0xFF00_053C,
    0xFF00_1830,
    0xFF00_2800,
    0xFF00_2E00,
    0xFF00_2C08,
    0xFF32_2418,
    0xFF00_0000,
    0xFF00_0000,
    0xFF00_0000,
    0xFFAD_ADAD,
    0xFFD9_5C1F,
    0xFFFF_4040,
    0xFFD9_286C,
    0xFFB5_1898,
    0xFF6E_18A0,
    0xFF20_18A8,
    0xFF00_248C,
    0xFF00_4074,
    0xFF00_5C28,
    0xFF00_7800,
    0xFF00_7820,
    0xFF50_7440,
    0xFF00_0000,
    0xFF00_0000,
    0xFF00_0000,
    0xFFFF_FFFF,
    0xFFFF_B070,
    0xFFFF_8880,
    0xFFFF_70C0,
    0xFFFF_68F8,
    0xFFCC_70F8,
    0xFF78_78F8,
    0xFF38_90F0,
    0xFF20_B0D0,
    0xFF20_D080,
    0xFF38_E040,
    0xFF70_E040,
    0xFFC0_D070,
    0xFF40_4040,
    0xFF00_0000,
    0xFF00_0000,
    0xFFFF_FFFF,
    0xFFFF_E0C8,
    0xFFFF_D0D0,
    0xFFFF_C8E8,
    0xFFFF_C0F8,
    0xFFE8_C8F8,
    0xFFC8_D0F8,
    0xFFB0_E0F8,
    0xFFA8_F0E8,
    0xFFA8_F8D0,
    0xFFC0_F8B8,
    0xFFE0_F8B8,
    0xFFFF_F0C8,
    0xFFA0_A0A0,
    0xFF00_0000,
    0xFF00_0000,
];

impl Ppu {
    /// Redraw 256×240 into `screen` and update sprite-0 / overflow flags.
    pub fn paint(&mut self, screen: &mut Framebuffer) {
        screen.fill(nes_colour(self.palette_entry(0)));

        let show_bg = self.mask & MASK_BG != 0;
        let show_sp = self.mask & MASK_SP != 0;
        if !show_bg && !show_sp {
            return;
        }

        let vram = self.vram.borrow();
        let mut bg_opaque = [false; (SCREEN_W as usize) * (SCREEN_H as usize)];
        if show_bg {
            self.paint_background(screen, &vram, &mut bg_opaque);
        }

        let mut overflow = false;
        let mut sprite0_hit = false;
        if show_sp {
            self.paint_sprites(screen, &vram, &bg_opaque, &mut overflow, &mut sprite0_hit);
        }
        drop(vram);

        if overflow {
            self.status |= STATUS_OVERFLOW;
        }
        if sprite0_hit {
            self.status |= STATUS_SPRITE0;
        }
    }

    fn paint_background(
        &self,
        screen: &mut Framebuffer,
        vram: &[u8; VRAM_LEN],
        opaque: &mut [bool],
    ) {
        // Frame-level paint uses the nametable PPUCTRL selects; scroll comes from t / fine_x.
        let nt_base = 0x2000u16 | (u16::from(self.ctrl & 0x03) << 10);
        let coarse_x = self.t & 0x1F;
        let coarse_y = (self.t >> 5) & 0x1F;
        let fine_y = (self.t >> 12) & 0x07;
        let pattern_base = if self.ctrl & CTRL_BG_TABLE != 0 {
            0x1000u16
        } else {
            0
        };
        let clip_left = self.mask & MASK_LEFT_BG == 0;

        for py in 0..SCREEN_H {
            let y = py + coarse_y * 8 + fine_y;
            let tile_y = (y / 8) % 30;
            let row = y % 8;
            for px in 0..SCREEN_W {
                if clip_left && px < 8 {
                    continue;
                }
                let x = px + coarse_x * 8 + u16::from(self.fine_x);
                let tile_x = (x / 8) % 32;
                let col = x % 8;

                let nt_addr = map_ppu_addr(nt_base + tile_y * 32 + tile_x, self.nametable_mirror());
                let tile = vram[usize::from(nt_addr)];
                let attr_addr = map_ppu_addr(
                    nt_base + 0x3C0 + (tile_y / 4) * 8 + (tile_x / 4),
                    self.nametable_mirror(),
                );
                let attr = vram[usize::from(attr_addr)];
                let shift = ((tile_y & 2) << 1) | (tile_x & 2);
                let palette = (attr >> shift) & 0x03;

                let pattern = pattern_base + u16::from(tile) * 16;
                let lo = vram[usize::from((pattern + row) & 0x3FFF)];
                let hi = vram[usize::from((pattern + row + 8) & 0x3FFF)];
                let bit = 7 - col;
                let pixel = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
                if pixel == 0 {
                    continue;
                }
                let colour = self.palette_entry(usize::from(palette) * 4 + usize::from(pixel));
                screen.set_pixel(px, py, nes_colour(colour));
                opaque[usize::from(py) * usize::from(SCREEN_W) + usize::from(px)] = true;
            }
        }
    }

    fn paint_sprites(
        &self,
        screen: &mut Framebuffer,
        vram: &[u8; VRAM_LEN],
        bg_opaque: &[bool],
        overflow: &mut bool,
        sprite0_hit: &mut bool,
    ) {
        let tall = self.ctrl & CTRL_TALL != 0;
        let height = if tall { 16u16 } else { 8 };
        let clip_left = self.mask & MASK_LEFT_SP == 0;

        // Per-line sprite lists (OAM order). More than eight set overflow.
        let mut on_line: [Vec<usize>; SCREEN_H as usize] = std::array::from_fn(|_| Vec::new());
        for sprite in 0..64 {
            let top = u16::from(self.oam[sprite * 4]).wrapping_add(1);
            for row in 0..height {
                let py = top + row;
                if py < SCREEN_H {
                    on_line[usize::from(py)].push(sprite);
                }
            }
        }
        for sprites in &on_line {
            if sprites.len() > 8 {
                *overflow = true;
                break;
            }
        }

        // Draw back-to-front so lower OAM index wins.
        for sprite in (0..64).rev() {
            let base = sprite * 4;
            let top = u16::from(self.oam[base]).wrapping_add(1);
            let tile = self.oam[base + 1];
            let attr = self.oam[base + 2];
            let left = u16::from(self.oam[base + 3]);
            let flip_h = attr & 0x40 != 0;
            let flip_v = attr & 0x80 != 0;
            let behind = attr & 0x20 != 0;
            let sp_palette = attr & 0x03;

            for row in 0..height {
                let py = top + row;
                if py >= SCREEN_H {
                    continue;
                }
                let drawn = on_line[usize::from(py)]
                    .iter()
                    .take(8)
                    .any(|&s| s == sprite);
                if !drawn {
                    continue;
                }

                let mut tile_row = row;
                if flip_v {
                    tile_row = height - 1 - row;
                }
                let (pattern_base, tile_index, row_in_tile) = if tall {
                    let table = if tile & 1 != 0 { 0x1000u16 } else { 0 };
                    let top_tile = tile & 0xFE;
                    if tile_row < 8 {
                        (table, top_tile, tile_row)
                    } else {
                        (table, top_tile | 1, tile_row - 8)
                    }
                } else {
                    let table = if self.ctrl & CTRL_SPRITE_TABLE != 0 {
                        0x1000u16
                    } else {
                        0
                    };
                    (table, tile, tile_row)
                };
                let pattern = pattern_base + u16::from(tile_index) * 16;
                let lo = vram[usize::from((pattern + row_in_tile) & 0x3FFF)];
                let hi = vram[usize::from((pattern + row_in_tile + 8) & 0x3FFF)];

                for col in 0..8u16 {
                    let sx = if flip_h { left + (7 - col) } else { left + col };
                    if sx >= SCREEN_W || (clip_left && sx < 8) {
                        continue;
                    }
                    let bit = 7 - col;
                    let pixel = ((hi >> bit) & 1) << 1 | ((lo >> bit) & 1);
                    if pixel == 0 {
                        continue;
                    }
                    let idx = usize::from(py) * usize::from(SCREEN_W) + usize::from(sx);
                    let bg = bg_opaque[idx];
                    if sprite == 0 && bg && sx != 255 {
                        *sprite0_hit = true;
                    }
                    if behind && bg {
                        continue;
                    }
                    let colour =
                        self.palette_entry(0x10 + usize::from(sp_palette) * 4 + usize::from(pixel));
                    screen.set_pixel(sx, py, nes_colour(colour));
                }
            }
        }
    }

    fn palette_entry(&self, index: usize) -> u8 {
        let mut i = index & 0x1F;
        if i & 0x13 == 0x10 {
            i &= !0x10;
        }
        let mut entry = self.palette[i] & 0x3F;
        if self.mask & MASK_GREY != 0 {
            entry &= 0x30;
        }
        entry
    }
}

impl Video for Ppu {
    fn refresh(&mut self, _bus: &SharedBus, screen: &mut Framebuffer) {
        self.paint(screen);
    }
}

fn nes_colour(index: u8) -> u32 {
    NES_PALETTE[usize::from(index & 0x3F)]
}

#[cfg(test)]
mod tests {
    use crate::Device;
    use crate::Framebuffer;

    use super::{NES_PALETTE, SCREEN_H, SCREEN_W};
    use crate::devices::ppu::{Ppu, STATUS_OVERFLOW, STATUS_SPRITE0};

    fn solid_tile(vram: &mut [u8], tile: u8, table: u16) {
        let base = usize::from(table) + usize::from(tile) * 16;
        for row in 0..8 {
            vram[base + row] = 0xFF;
            vram[base + row + 8] = 0x00;
        }
    }

    #[test]
    fn a_nametable_tile_and_sprite0_overlap_paint_and_hit() {
        let mut ppu = Ppu::new();
        ppu.write(0, 0x00);
        ppu.write(1, 0x1E);
        {
            let mut vram = ppu.vram_mut();
            vram[0x2000] = 1;
            solid_tile(&mut *vram, 1, 0);
        }
        ppu.write(6, 0x3F);
        ppu.write(6, 0x00);
        ppu.write(7, 0x0F);
        ppu.write(6, 0x3F);
        ppu.write(6, 0x01);
        ppu.write(7, 0x01);
        ppu.write(6, 0x3F);
        ppu.write(6, 0x11);
        ppu.write(7, 0x05);
        // Restore scroll after PPUADDR clobbered loopy t.
        ppu.write(5, 0);
        ppu.write(5, 0);
        ppu.write(0, 0x00);

        ppu.write(3, 0);
        ppu.write(4, 0); // top of sprite at scanline 1
        ppu.write(4, 1);
        ppu.write(4, 0);
        ppu.write(4, 0);
        assert_eq!(ppu.oam()[0], 0);
        assert_eq!(ppu.oam()[1], 1);

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        ppu.paint(&mut screen);
        assert_eq!(
            screen.get_pixel(0, 1),
            NES_PALETTE[5],
            "sprite pixel at (0,1)"
        );
        assert!(ppu.status_bits() & STATUS_SPRITE0 != 0);
        assert_eq!(screen.get_pixel(0, 0), NES_PALETTE[1], "bg only on line 0");
    }

    #[test]
    fn nine_sprites_on_one_line_set_overflow() {
        let mut ppu = Ppu::new();
        ppu.write(1, 0x14);
        {
            let mut vram = ppu.vram_mut();
            solid_tile(&mut *vram, 1, 0);
        }
        ppu.write(6, 0x3F);
        ppu.write(6, 0x11);
        ppu.write(7, 0x01);
        ppu.write(3, 0);
        for i in 0..9u8 {
            ppu.write(4, 0x10);
            ppu.write(4, 1);
            ppu.write(4, 0);
            ppu.write(4, i * 8);
        }
        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        ppu.paint(&mut screen);
        assert!(ppu.status_bits() & STATUS_OVERFLOW != 0);
    }
}
