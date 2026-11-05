//! Frame-level TMS9918A picture: Graphic I/II, text, multicolor, and sprites.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video};

use super::{
    REG0_M3, REG1_BLANK, REG1_M1, REG1_M2, REG1_MAG, REG1_SIZE, STATUS_COINC, STATUS_FIFTH,
    Tms9918a,
};

const SCREEN_W: u16 = 256;
const SCREEN_H: u16 = 192;
const SPRITES_PER_LINE: usize = 4;
const SPRITE_END_Y: u8 = 0xD0;
const TEXT_ORIGIN_X: u16 = 8;

/// TMS9918A palette as `0xAABBGGRR`. Index 0 is transparent.
const PALETTE: [u32; 16] = [
    0x0000_0000,
    0xFF00_0000,
    0xFF49_B83E,
    0xFF7D_D074,
    0xFFE0_5559,
    0xFFF1_7680,
    0xFF51_5EB9,
    0xFFEF_DB65,
    0xFF59_64D9,
    0xFF7D_89FF,
    0xFF5E_C3CC,
    0xFF87_D0DE,
    0xFF41_A23A,
    0xFFB5_66B7,
    0xFFCC_CCCC,
    0xFFFF_FFFF,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    GraphicI,
    GraphicIi,
    Text,
    Multicolor,
    Blank,
}

impl Tms9918a {
    /// Redraw 256×192 into `screen` and update sprite status bits.
    pub fn paint(&mut self, screen: &mut Framebuffer) {
        let backdrop = opaque_colour(self.backdrop());
        screen.fill(backdrop);

        self.status &= !(STATUS_FIFTH | STATUS_COINC);

        if self.regs[1] & REG1_BLANK == 0 {
            return;
        }

        let mode = self.mode();
        match mode {
            Mode::Blank => {}
            Mode::GraphicI => self.paint_graphic_i(screen, backdrop),
            Mode::GraphicIi => self.paint_graphic_ii(screen, backdrop),
            Mode::Text => self.paint_text(screen, backdrop),
            Mode::Multicolor => self.paint_multicolor(screen, backdrop),
        }

        if matches!(mode, Mode::GraphicI | Mode::GraphicIi | Mode::Multicolor) {
            self.paint_sprites(screen);
        }
    }

    fn mode(&self) -> Mode {
        let m1 = self.regs[1] & REG1_M1 != 0;
        let m2 = self.regs[1] & REG1_M2 != 0;
        let m3 = self.regs[0] & REG0_M3 != 0;
        match (m1, m2, m3) {
            (false, false, false) => Mode::GraphicI,
            (false, false, true) => Mode::GraphicIi,
            (true, false, false) => Mode::Text,
            (false, true, false) => Mode::Multicolor,
            _ => Mode::Blank,
        }
    }

    fn name_base(&self) -> u16 {
        u16::from(self.regs[2] & 0x0F) << 10
    }

    fn color_base(&self) -> u16 {
        u16::from(self.regs[3]) << 6
    }

    fn pattern_base(&self) -> u16 {
        u16::from(self.regs[4] & 0x07) << 11
    }

    fn sprite_attr_base(&self) -> u16 {
        u16::from(self.regs[5] & 0x7F) << 7
    }

    fn sprite_pattern_base(&self) -> u16 {
        u16::from(self.regs[6] & 0x07) << 11
    }

    fn vram_at(&self, address: u16) -> u8 {
        self.vram[usize::from(address & 0x3FFF)]
    }

    fn paint_graphic_i(&self, screen: &mut Framebuffer, backdrop: u32) {
        let name = self.name_base();
        let color = self.color_base();
        let pattern = self.pattern_base();
        for ty in 0..24u16 {
            for tx in 0..32u16 {
                let tile = u16::from(self.vram_at(name + ty * 32 + tx));
                let colour_byte = self.vram_at(color + tile / 8);
                let fg = colour_byte >> 4;
                let bg = colour_byte & 0x0F;
                for row in 0..8u16 {
                    let bits = self.vram_at(pattern + tile * 8 + row);
                    for col in 0..8u16 {
                        let on = bits & (0x80 >> col) != 0;
                        let index = if on { fg } else { bg };
                        screen.set_pixel(tx * 8 + col, ty * 8 + row, pixel_colour(index, backdrop));
                    }
                }
            }
        }
    }

    fn paint_graphic_ii(&self, screen: &mut Framebuffer, backdrop: u32) {
        let name = self.name_base();
        let color_base = self.color_base() & 0x2000;
        let pattern_base = self.pattern_base() & 0x2000;
        for ty in 0..24u16 {
            let band = ty / 8;
            for tx in 0..32u16 {
                let tile = u16::from(self.vram_at(name + ty * 32 + tx));
                let pattern = pattern_base + band * 0x800 + tile * 8;
                let color = color_base + band * 0x800 + tile * 8;
                for row in 0..8u16 {
                    let bits = self.vram_at(pattern + row);
                    let colour_byte = self.vram_at(color + row);
                    let fg = colour_byte >> 4;
                    let bg = colour_byte & 0x0F;
                    for col in 0..8u16 {
                        let on = bits & (0x80 >> col) != 0;
                        let index = if on { fg } else { bg };
                        screen.set_pixel(tx * 8 + col, ty * 8 + row, pixel_colour(index, backdrop));
                    }
                }
            }
        }
    }

    fn paint_text(&self, screen: &mut Framebuffer, backdrop: u32) {
        let name = self.name_base();
        let pattern = self.pattern_base();
        let fg = opaque_colour(self.regs[7] >> 4);
        let bg = pixel_colour(self.regs[7] & 0x0F, backdrop);
        for ty in 0..24u16 {
            for tx in 0..40u16 {
                let tile = u16::from(self.vram_at(name + ty * 40 + tx));
                for row in 0..8u16 {
                    let bits = self.vram_at(pattern + tile * 8 + row);
                    for col in 0..6u16 {
                        let on = bits & (0x80 >> col) != 0;
                        let rgb = if on { fg } else { bg };
                        screen.set_pixel(TEXT_ORIGIN_X + tx * 6 + col, ty * 8 + row, rgb);
                    }
                }
            }
        }
    }

    fn paint_multicolor(&self, screen: &mut Framebuffer, backdrop: u32) {
        let name = self.name_base();
        let pattern = self.pattern_base();
        for ty in 0..24u16 {
            for tx in 0..32u16 {
                let tile = u16::from(self.vram_at(name + ty * 32 + tx));
                for block_row in 0..4u16 {
                    let byte = self.vram_at(pattern + tile * 8 + block_row);
                    let left = byte >> 4;
                    let right = byte & 0x0F;
                    for (half, index) in [(0u16, left), (1u16, right)] {
                        let rgb = pixel_colour(index, backdrop);
                        let ox = tx * 8 + half * 4;
                        let oy = ty * 8 + block_row * 2;
                        for dy in 0..2u16 {
                            for dx in 0..4u16 {
                                screen.set_pixel(ox + dx, oy + dy, rgb);
                            }
                        }
                    }
                }
            }
        }
    }

    fn paint_sprites(&mut self, screen: &mut Framebuffer) {
        let attr = self.sprite_attr_base();
        let pattern_base = self.sprite_pattern_base();
        let tall = self.regs[1] & REG1_SIZE != 0;
        let mag = self.regs[1] & REG1_MAG != 0;
        let size = if tall { 16u16 } else { 8 };
        let pixel_size = if mag { size * 2 } else { size };

        let mut sprites: Vec<(u8, u8, u8, u8)> = Vec::new();
        for index in 0..32u8 {
            let base = attr + u16::from(index) * 4;
            let y = self.vram_at(base);
            if y == SPRITE_END_Y {
                break;
            }
            let x = self.vram_at(base + 1);
            let pattern = self.vram_at(base + 2);
            let color = self.vram_at(base + 3);
            sprites.push((y, x, pattern, color));
        }

        let mut on_line: [Vec<usize>; SCREEN_H as usize] = std::array::from_fn(|_| Vec::new());
        for (sprite, &(y, _, _, _)) in sprites.iter().enumerate() {
            let top = u16::from(y).wrapping_add(1);
            for row in 0..pixel_size {
                let py = top + row;
                if py < SCREEN_H {
                    on_line[usize::from(py)].push(sprite);
                }
            }
        }

        for line in &on_line {
            if line.len() > SPRITES_PER_LINE {
                let fifth = line[SPRITES_PER_LINE] as u8 & 0x1F;
                self.status = (self.status & 0xE0) | STATUS_FIFTH | fifth;
                break;
            }
        }

        let mut cover = [0u8; (SCREEN_W as usize) * (SCREEN_H as usize)];
        let mut collision = false;

        for (sprite, &(y, x_byte, pattern, color_byte)) in sprites.iter().enumerate().rev() {
            let top = u16::from(y).wrapping_add(1);
            let early = x_byte & 0x80 != 0;
            let left = i32::from(x_byte & 0x7F) - if early { 32 } else { 0 };
            let sprite_colour = color_byte & 0x0F;
            if sprite_colour == 0 {
                continue;
            }
            let rgb = opaque_colour(sprite_colour);
            let tile = if tall { pattern & 0xFC } else { pattern };

            for row in 0..pixel_size {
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

                let src_row = if mag { row / 2 } else { row };
                for col in 0..pixel_size {
                    let sx = left + i32::from(col);
                    if !(0..i32::from(SCREEN_W)).contains(&sx) {
                        continue;
                    }
                    let src_col = if mag { col / 2 } else { col };
                    let (pat, bit_row, bit_col) = if tall {
                        let quad = (src_row / 8) * 2 + src_col / 8;
                        (u16::from(tile) + quad, src_row % 8, src_col % 8)
                    } else {
                        (u16::from(tile), src_row, src_col)
                    };
                    let bits = self.vram_at(pattern_base + pat * 8 + bit_row);
                    if bits & (0x80 >> bit_col) == 0 {
                        continue;
                    }
                    let sx = sx as u16;
                    let idx = usize::from(py) * usize::from(SCREEN_W) + usize::from(sx);
                    if cover[idx] != 0 {
                        collision = true;
                    } else {
                        cover[idx] = sprite_colour;
                    }
                    screen.set_pixel(sx, py, rgb);
                }
            }
        }

        if collision {
            self.status |= STATUS_COINC;
        }
    }
}

impl Video for Tms9918a {
    fn refresh(&mut self, _bus: &SharedBus, screen: &mut Framebuffer) {
        self.paint(screen);
    }
}

fn opaque_colour(index: u8) -> u32 {
    let i = index & 0x0F;
    if i == 0 {
        PALETTE[1]
    } else {
        PALETTE[usize::from(i)]
    }
}

fn pixel_colour(index: u8, backdrop: u32) -> u32 {
    let i = index & 0x0F;
    if i == 0 {
        backdrop
    } else {
        PALETTE[usize::from(i)]
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;
    use crate::Framebuffer;

    use super::{PALETTE, SCREEN_H, SCREEN_W};
    use crate::devices::tms9918a::Tms9918a;

    fn write_reg(vdp: &mut Tms9918a, reg: u8, value: u8) {
        vdp.write(1, value);
        vdp.write(1, 0x80 | reg);
    }

    fn write_vram(vdp: &mut Tms9918a, address: u16, bytes: &[u8]) {
        vdp.write(1, (address & 0xFF) as u8);
        vdp.write(1, ((address >> 8) as u8) & 0x3F);
        for byte in bytes {
            vdp.write(0, *byte);
        }
    }

    #[test]
    fn graphic_i_paints_a_solid_cell() {
        let mut vdp = Tms9918a::new();
        write_reg(&mut vdp, 1, 0xC0); // display on
        write_reg(&mut vdp, 2, 0x06); // name at 0x1800
        write_reg(&mut vdp, 3, 0x80); // color at 0x2000
        write_reg(&mut vdp, 4, 0x00); // pattern at 0
        write_reg(&mut vdp, 7, 0x01); // backdrop black
        write_vram(&mut vdp, 0x0000, &[0xFF; 8]); // tile 0 solid
        write_vram(&mut vdp, 0x2000, &[0xF0]); // tile group 0: fg white, bg transparent
        write_vram(&mut vdp, 0x1800, &[0x00]); // name (0,0)

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[15]);
        assert_eq!(screen.get_pixel(7, 7), PALETTE[15]);
    }

    #[test]
    fn graphic_ii_paints_a_known_cell() {
        let mut vdp = Tms9918a::new();
        write_reg(&mut vdp, 0, 0x02); // M3
        write_reg(&mut vdp, 1, 0xC0);
        write_reg(&mut vdp, 2, 0x06); // name 0x1800
        write_reg(&mut vdp, 3, 0xFF); // color base masked to 0x2000
        write_reg(&mut vdp, 4, 0x03); // pattern base masked to 0x0000
        write_reg(&mut vdp, 7, 0x01);
        write_vram(&mut vdp, 0x1800, &[0x00]);
        write_vram(&mut vdp, 0x0000, &[0xFF; 8]); // band 0 tile 0 pattern
        write_vram(&mut vdp, 0x2000, &[0x20; 8]); // fg green

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[2]);
    }

    #[test]
    fn text_paints_a_glyph_in_the_centered_row() {
        let mut vdp = Tms9918a::new();
        write_reg(&mut vdp, 1, 0xD0); // M1 + display
        write_reg(&mut vdp, 2, 0x00); // name at 0
        write_reg(&mut vdp, 4, 0x01); // pattern at 0x800
        write_reg(&mut vdp, 7, 0xF1); // white on black
        write_vram(&mut vdp, 0x0000, &[0x00]); // glyph 0 at (0,0)
        write_vram(&mut vdp, 0x0800, &[0xFC; 8]); // six leftmost bits set

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[1]); // left backdrop
        assert_eq!(screen.get_pixel(8, 0), PALETTE[15]);
        assert_eq!(screen.get_pixel(13, 0), PALETTE[15]);
    }

    #[test]
    fn multicolor_paints_a_four_by_four_block() {
        let mut vdp = Tms9918a::new();
        write_reg(&mut vdp, 1, 0xC8); // M2 + display
        write_reg(&mut vdp, 2, 0x02); // name at 0x0800
        write_reg(&mut vdp, 4, 0x00); // pattern at 0
        write_reg(&mut vdp, 7, 0x01);
        write_vram(&mut vdp, 0x0800, &[0x00]); // name (0,0) → tile 0
        write_vram(&mut vdp, 0x0000, &[0x40]); // left red, right transparent

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[4]);
        assert_eq!(screen.get_pixel(3, 1), PALETTE[4]);
        assert_eq!(screen.get_pixel(4, 0), PALETTE[1]); // backdrop
    }

    #[test]
    fn a_fifth_sprite_on_one_line_sets_bit_6_and_is_not_drawn() {
        let mut vdp = Tms9918a::new();
        write_reg(&mut vdp, 1, 0xC0);
        write_reg(&mut vdp, 5, 0x20); // SAT at 0x1000
        write_reg(&mut vdp, 6, 0x00); // sprite patterns at 0
        write_reg(&mut vdp, 7, 0x01);
        write_vram(&mut vdp, 0x0000, &[0xFF; 8]); // solid sprite tile
        for sprite in 0..5u8 {
            let base = 0x1000 + u16::from(sprite) * 4;
            write_vram(&mut vdp, base, &[0x00, sprite * 8, 0x00, 0x0F]); // Y=0 → line 1
        }
        write_vram(&mut vdp, 0x1000 + 5 * 4, &[0xD0]);

        let mut screen = Framebuffer::new(SCREEN_W, SCREEN_H);
        vdp.paint(&mut screen);
        let status = vdp.read(1);
        assert_eq!(status & 0x40, 0x40);
        assert_eq!(status & 0x1F, 4); // fifth sprite index
        // Sprite 4 starts at x=32; it must not be drawn.
        assert_eq!(screen.get_pixel(32, 1), PALETTE[1]);
        assert_eq!(screen.get_pixel(0, 1), PALETTE[15]);
    }
}
