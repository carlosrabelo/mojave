//! Frame-level Master System mode-4 picture and sprites.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video};

use super::{
    REG0_HIDE_LEFT, REG1_DISPLAY, REG1_SPRITE_SIZE, STATUS_COLLISION, STATUS_OVERFLOW, SmsVdp,
    VRAM_LEN,
};

const SCREEN_W: u16 = 256;
const SCREEN_H: u16 = 192;
const NAME_ROWS: u16 = 28;
const SPRITES_PER_LINE: usize = 4;
const SPRITE_END_Y: u8 = 0xD0;

impl SmsVdp {
    /// Redraw 256×192 into `screen` and update sprite overflow / collision.
    pub fn paint(&mut self, screen: &mut Framebuffer) {
        let border = sms_colour(self.cram(usize::from(self.border_color())));
        screen.fill(border);

        self.status &= !(STATUS_OVERFLOW | STATUS_COLLISION);
        if self.regs[1] & REG1_DISPLAY == 0 {
            return;
        }

        let mut bg_priority = [false; (SCREEN_W as usize) * (SCREEN_H as usize)];
        let mut bg_opaque = [false; (SCREEN_W as usize) * (SCREEN_H as usize)];
        self.paint_background(screen, &mut bg_opaque, &mut bg_priority);
        self.paint_sprites(screen, &bg_opaque, &bg_priority);
    }

    fn paint_background(
        &self,
        screen: &mut Framebuffer,
        opaque: &mut [bool],
        priority: &mut [bool],
    ) {
        let name_base = u16::from(self.regs[2] & 0x0E) << 10;
        let hscroll = u16::from(self.regs[8]);
        let vscroll = u16::from(self.regs[9]);
        let hide_left = self.regs[0] & REG0_HIDE_LEFT != 0;

        for py in 0..SCREEN_H {
            let scrolled_y = (py + vscroll) % (NAME_ROWS * 8);
            let tile_y = scrolled_y / 8;
            let row_in_tile = scrolled_y % 8;

            for px in 0..SCREEN_W {
                if hide_left && px < 8 {
                    continue;
                }

                let scrolled_x = (px + (256 - hscroll)) & 0xFF;
                let tile_x = scrolled_x / 8;
                let col_in_tile = scrolled_x % 8;

                let entry_addr = usize::from((name_base + tile_y * 64 + tile_x * 2) & 0x3FFF);
                let entry = u16::from(self.vram[entry_addr])
                    | (u16::from(self.vram[(entry_addr + 1) & 0x3FFF]) << 8);
                let pattern = entry & 0x1FF;
                let flip_h = entry & 0x0200 != 0;
                let flip_v = entry & 0x0400 != 0;
                let palette = if entry & 0x0800 != 0 { 1u8 } else { 0 };
                let high_priority = entry & 0x1000 != 0;

                let row = if flip_v { 7 - row_in_tile } else { row_in_tile };
                let col = if flip_h { 7 - col_in_tile } else { col_in_tile };
                let colour = tile_pixel(&self.vram, 0, pattern, row, col);
                if colour == 0 && palette == 0 {
                    continue;
                }

                let rgb = sms_colour(self.cram(usize::from(palette) * 16 + usize::from(colour)));
                screen.set_pixel(px, py, rgb);
                let idx = usize::from(py) * usize::from(SCREEN_W) + usize::from(px);
                opaque[idx] = true;
                priority[idx] = high_priority;
            }
        }
    }

    fn paint_sprites(
        &mut self,
        screen: &mut Framebuffer,
        bg_opaque: &[bool],
        bg_priority: &[bool],
    ) {
        let sat = u16::from(self.regs[5] & 0x7E) << 6;
        let pattern_base = if self.regs[6] & 0x04 != 0 {
            0x2000u16
        } else {
            0
        };
        let tall = self.regs[1] & REG1_SPRITE_SIZE != 0;
        let height = if tall { 16u16 } else { 8 };
        let hide_left = self.regs[0] & REG0_HIDE_LEFT != 0;

        let mut sprites: Vec<(u8, u8, u8)> = Vec::new();
        for index in 0..64u8 {
            let y = self.vram[usize::from((sat + u16::from(index)) & 0x3FFF)];
            if y == SPRITE_END_Y {
                break;
            }
            let pair = sat + 0x80 + u16::from(index) * 2;
            let x = self.vram[usize::from(pair & 0x3FFF)];
            let pattern = self.vram[usize::from((pair + 1) & 0x3FFF)];
            sprites.push((y, x, pattern));
        }

        let mut on_line: [Vec<usize>; SCREEN_H as usize] = std::array::from_fn(|_| Vec::new());
        for (sprite, &(y, _, _)) in sprites.iter().enumerate() {
            let top = u16::from(y).wrapping_add(1);
            for row in 0..height {
                let py = top + row;
                if py < SCREEN_H {
                    on_line[usize::from(py)].push(sprite);
                }
            }
        }

        let mut overflow = false;
        for line in &on_line {
            if line.len() > SPRITES_PER_LINE {
                overflow = true;
                break;
            }
        }
        if overflow {
            self.status |= STATUS_OVERFLOW;
        }

        let mut sprite_cover = [0u8; (SCREEN_W as usize) * (SCREEN_H as usize)];
        let mut collision = false;

        for (sprite, &(y, x, pattern)) in sprites.iter().enumerate().rev() {
            let top = u16::from(y).wrapping_add(1);
            let left = u16::from(x);
            let tile = if tall { pattern & 0xFE } else { pattern };

            for row in 0..height {
                let py = top + row;
                if py >= SCREEN_H {
                    continue;
                }
                let drawn = on_line[usize::from(py)]
                    .iter()
                    .take(SPRITES_PER_LINE)
                    .any(|&s| s == sprite);
                if !drawn {
                    continue;
                }

                let row_in_pattern = row;
                let (tile_index, row_in_tile) = if tall {
                    if row_in_pattern < 8 {
                        (tile, row_in_pattern)
                    } else {
                        (tile | 1, row_in_pattern - 8)
                    }
                } else {
                    (tile, row_in_pattern)
                };

                for col in 0..8u16 {
                    let sx = left + col;
                    if sx >= SCREEN_W || (hide_left && sx < 8) {
                        continue;
                    }
                    let colour = tile_pixel(
                        &self.vram,
                        pattern_base,
                        u16::from(tile_index),
                        row_in_tile,
                        col,
                    );
                    if colour == 0 {
                        continue;
                    }
                    let idx = usize::from(py) * usize::from(SCREEN_W) + usize::from(sx);
                    if sprite_cover[idx] != 0 {
                        collision = true;
                    } else {
                        sprite_cover[idx] = colour;
                    }
                    if bg_opaque[idx] && bg_priority[idx] {
                        continue;
                    }
                    let rgb = sms_colour(self.cram(16 + usize::from(colour)));
                    screen.set_pixel(sx, py, rgb);
                }
            }
        }

        if collision {
            self.status |= STATUS_COLLISION;
        }
    }
}

impl Video for SmsVdp {
    fn refresh(&mut self, _bus: &SharedBus, screen: &mut Framebuffer) {
        self.paint(screen);
    }
}

fn tile_pixel(vram: &[u8; VRAM_LEN], pattern_base: u16, tile: u16, row: u16, col: u16) -> u8 {
    let base = (pattern_base + tile * 32 + row * 4) & 0x3FFF;
    let bit = 7 - (col & 7);
    let mut pixel = 0u8;
    for plane in 0..4u16 {
        let byte = vram[usize::from((base + plane) & 0x3FFF)];
        if byte & (1 << bit) != 0 {
            pixel |= 1 << plane;
        }
    }
    pixel
}

fn sms_colour(entry: u8) -> u32 {
    let c = entry & 0x3F;
    let r = u32::from(c & 0x03) * 85;
    let g = u32::from((c >> 2) & 0x03) * 85;
    let b = u32::from((c >> 4) & 0x03) * 85;
    0xFF00_0000 | (b << 16) | (g << 8) | r
}

#[cfg(test)]
mod tests {
    use crate::Device;
    use crate::Framebuffer;

    use super::{SCREEN_H, SCREEN_W, sms_colour};
    use crate::devices::sms_vdp::SmsVdp;

    fn write_reg(vdp: &mut SmsVdp, reg: u8, value: u8) {
        vdp.write(1, value);
        vdp.write(1, 0x80 | reg);
    }

    fn write_vram(vdp: &mut SmsVdp, address: u16, bytes: &[u8]) {
        vdp.write(1, (address & 0xFF) as u8);
        vdp.write(1, 0x40 | ((address >> 8) as u8 & 0x3F));
        for byte in bytes {
            vdp.write(0, *byte);
        }
    }

    fn write_cram(vdp: &mut SmsVdp, index: u8, value: u8) {
        vdp.write(1, index);
        vdp.write(1, 0xC0);
        vdp.write(0, value);
    }

    #[test]
    fn a_mode4_tile_paints_four_bit_planes_into_one_pixel() {
        let mut vdp = SmsVdp::new();
        write_reg(&mut vdp, 1, 0x40); // display on
        write_reg(&mut vdp, 2, 0x0E); // name table at 0x3800
        // Planes for row 0: bit 7 set on planes 0 and 2 → colour 0b0101 = 5.
        let mut tile = [0u8; 32];
        tile[0] = 0x80; // plane 0
        tile[2] = 0x80; // plane 2
        write_vram(&mut vdp, 0x0000, &tile);
        // Name-table entry at (0,0): pattern 0, palette 0.
        write_vram(&mut vdp, 0x3800, &[0x00, 0x00]);
        write_cram(&mut vdp, 5, 0x2A); // RR=2, GG=2, BB=2 → mid greyish

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), sms_colour(0x2A));
    }

    #[test]
    fn display_off_fills_with_the_border_colour() {
        let mut vdp = SmsVdp::new();
        write_reg(&mut vdp, 7, 0x03);
        write_cram(&mut vdp, 3, 0x30); // blue
        write_reg(&mut vdp, 1, 0x00); // display off

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(10, 10), sms_colour(0x30));
    }

    #[test]
    fn a_fifth_sprite_on_one_line_sets_overflow() {
        let mut vdp = SmsVdp::new();
        write_reg(&mut vdp, 1, 0x40);
        write_reg(&mut vdp, 5, 0x7E); // SAT at 0x3F00
        for sprite in 0..5u8 {
            write_vram(&mut vdp, 0x3F00 + u16::from(sprite), &[0x00]); // Y = 0 → line 1
            write_vram(
                &mut vdp,
                0x3F80 + u16::from(sprite) * 2,
                &[sprite * 8, 0x00],
            );
        }
        // Solid opaque sprite tile: all planes set.
        write_vram(&mut vdp, 0x0000, &[0xFF; 32]);
        write_cram(&mut vdp, 16 + 15, 0x3F);

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(vdp.read(1) & 0x40, 0x40);
    }
}
