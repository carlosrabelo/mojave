//! Frame-level VIC-II picture from the stubbed bank and color nibbles.

use crate::framebuffer::Framebuffer;
use crate::{SharedBus, Video};

use super::{BANK_LEN, COLOR_LEN, IRQ_SPRITE_BG, IRQ_SPRITE_SPRITE, VicIi};

/// Commodore 64 palette as `0xAABBGGRR`.
const PALETTE: [u32; 16] = [
    0xFF00_0000, // 0 black
    0xFFFF_FFFF, // 1 white
    0xFF34_2A8B, // 2 red
    0xFFC8_C86F, // 3 cyan
    0xFFA3_418B, // 4 purple
    0xFF45_8543, // 5 green
    0xFFA3_3521, // 6 blue
    0xFF6B_E3EF, // 7 yellow
    0xFF2B_558F, // 8 orange
    0xFF1A_3C6D, // 9 brown
    0xFF6B_5BCA, // A light red
    0xFF44_4444, // B dark grey
    0xFF6C_6C6C, // C grey
    0xFF8E_CE87, // D light green
    0xFFD2_8A71, // E light blue
    0xFF95_9595, // F light grey
];

struct Frame<'a> {
    screen: &'a mut Framebuffer,
    fg: &'a mut [bool],
    width: u16,
    bank: &'a [u8; BANK_LEN],
}

struct Cell {
    name: u8,
    nibble: u8,
    ox: u16,
    oy: u16,
    row: u16,
    col: u16,
}

struct SpriteHit<'a> {
    plane: &'a mut [u8],
    sprite_bg: &'a mut u8,
    sprite_sprite: &'a mut u8,
    width: u16,
    height: u16,
}

struct SpriteDot {
    mask: u8,
    sx: i32,
    sy: i32,
    w: i32,
    h: i32,
    color: u32,
    behind: bool,
}

impl VicIi {
    /// Redraw the display window into `screen`.
    pub fn paint(&mut self, screen: &mut Framebuffer) {
        let border = colour(self.regs[0x20]);
        screen.fill(border);

        if self.regs[0x11] & 0x10 == 0 {
            return;
        }

        let (width, height) = self.window_size();
        let col0 = if self.regs[0x16] & 0x08 != 0 { 0 } else { 1 };
        let row0 = if self.regs[0x11] & 0x08 != 0 { 0 } else { 1 };
        let cols = width / 8;
        let rows = height / 8;

        let mut fg = vec![false; usize::from(width) * usize::from(height)];
        let bank = self.bank.borrow();
        let color_ram = self.color.borrow();

        let bitmap = self.regs[0x11] & 0x20 != 0;
        let ecm = self.regs[0x11] & 0x40 != 0;
        let mcm = self.regs[0x16] & 0x10 != 0;
        let screen_base = usize::from(self.regs[0x18] & 0xF0) << 6;
        let charset_base = usize::from(self.regs[0x18] & 0x0E) << 10;
        let bitmap_base = usize::from(self.regs[0x18] & 0x08) << 10;
        let backgrounds = [
            self.regs[0x21],
            self.regs[0x22],
            self.regs[0x23],
            self.regs[0x24],
        ];

        {
            let mut frame = Frame {
                screen,
                fg: &mut fg,
                width,
                bank: &bank,
            };
            for row in 0..rows {
                for col in 0..cols {
                    let cell = usize::from((row0 + row) * 40 + (col0 + col));
                    let paint = Cell {
                        name: bank[bank_index(screen_base + cell)],
                        nibble: color_ram[cell % COLOR_LEN] & 0x0F,
                        ox: col * 8,
                        oy: row * 8,
                        row: row0 + row,
                        col: col0 + col,
                    };
                    if bitmap {
                        paint_bitmap_cell(
                            &mut frame,
                            &paint,
                            bitmap_base,
                            screen_base,
                            backgrounds[0],
                            mcm,
                        );
                    } else {
                        paint_char_cell(&mut frame, &paint, charset_base, &backgrounds, mcm, ecm);
                    }
                }
            }
        }
        drop(bank);
        drop(color_ram);

        self.paint_sprites(screen, &fg, width, height);
    }

    fn paint_sprites(&mut self, screen: &mut Framebuffer, fg: &[bool], width: u16, height: u16) {
        let (origin_x, origin_y) =
            sprite_origin(self.regs[0x16] & 0x08 != 0, self.regs[0x11] & 0x08 != 0);
        let screen_base = usize::from(self.regs[0x18] & 0xF0) << 6;
        let bank = self.bank.borrow();
        let mut plane = vec![0u8; usize::from(width) * usize::from(height)];
        let mut sprite_bg = 0u8;
        let mut sprite_sprite = 0u8;
        let mut hit = SpriteHit {
            plane: &mut plane,
            sprite_bg: &mut sprite_bg,
            sprite_sprite: &mut sprite_sprite,
            width,
            height,
        };

        for sprite in (0..8).rev() {
            if self.regs[0x15] & (1 << sprite) == 0 {
                continue;
            }
            let x = u16::from(self.regs[sprite * 2])
                | (u16::from((self.regs[0x10] >> sprite) & 1) << 8);
            let y = u16::from(self.regs[sprite * 2 + 1]);
            let expand_x = self.regs[0x1D] & (1 << sprite) != 0;
            let expand_y = self.regs[0x17] & (1 << sprite) != 0;
            let multicolor = self.regs[0x1C] & (1 << sprite) != 0;
            let behind = self.regs[0x1B] & (1 << sprite) != 0;
            let sprite_colour = colour(self.regs[0x27 + sprite]);
            let mc0 = colour(self.regs[0x25]);
            let mc1 = colour(self.regs[0x26]);
            let pointer = usize::from(bank[bank_index(screen_base + 0x3F8 + sprite)]);
            let data = pointer * 64;
            let px0 = i32::from(x) - origin_x;
            let py0 = i32::from(y) - origin_y;
            let pixel_w = if expand_x { 2 } else { 1 };
            let pixel_h = if expand_y { 2 } else { 1 };
            let mask = 1u8 << sprite;

            for row in 0..21u16 {
                for byte in 0..3u16 {
                    let bits = bank[bank_index(data + usize::from(row) * 3 + usize::from(byte))];
                    if multicolor {
                        for pair in 0..4u16 {
                            let shift = 6 - pair * 2;
                            let code = (bits >> shift) & 0x03;
                            if code == 0 {
                                continue;
                            }
                            let color = match code {
                                1 => mc0,
                                2 => sprite_colour,
                                _ => mc1,
                            };
                            plot_sprite(
                                screen,
                                fg,
                                &mut hit,
                                &SpriteDot {
                                    mask,
                                    sx: px0 + i32::from(byte * 8 + pair * 2) * pixel_w,
                                    sy: py0 + i32::from(row) * pixel_h,
                                    w: pixel_w * 2,
                                    h: pixel_h,
                                    color,
                                    behind,
                                },
                            );
                        }
                    } else {
                        for bit in 0..8u16 {
                            if bits & (0x80 >> bit) == 0 {
                                continue;
                            }
                            plot_sprite(
                                screen,
                                fg,
                                &mut hit,
                                &SpriteDot {
                                    mask,
                                    sx: px0 + i32::from(byte * 8 + bit) * pixel_w,
                                    sy: py0 + i32::from(row) * pixel_h,
                                    w: pixel_w,
                                    h: pixel_h,
                                    color: sprite_colour,
                                    behind,
                                },
                            );
                        }
                    }
                }
            }
        }
        drop(bank);

        self.regs[0x1E] |= sprite_sprite;
        self.regs[0x1F] |= sprite_bg;
        if sprite_bg != 0 {
            self.status |= IRQ_SPRITE_BG;
        }
        if sprite_sprite != 0 {
            self.status |= IRQ_SPRITE_SPRITE;
        }
    }
}

impl Video for VicIi {
    fn refresh(&mut self, _bus: &SharedBus, screen: &mut Framebuffer) {
        self.paint(screen);
    }
}

fn paint_char_cell(
    frame: &mut Frame<'_>,
    cell: &Cell,
    charset_base: usize,
    backgrounds: &[u8; 4],
    mcm: bool,
    ecm: bool,
) {
    let (code, bg_index) = if ecm {
        (cell.name & 0x3F, usize::from(cell.name >> 6))
    } else {
        (cell.name, 0)
    };
    let bg = colour(backgrounds[bg_index.min(3)]);
    let glyph = charset_base + usize::from(code) * 8;
    let multi = mcm && cell.nibble & 0x08 != 0;
    let ink = colour(if multi {
        cell.nibble & 0x07
    } else {
        cell.nibble
    });

    for dy in 0..8u16 {
        let row = frame.bank[bank_index(glyph + usize::from(dy))];
        if multi {
            for pair in 0..4u16 {
                let shift = 6 - pair * 2;
                let pair_code = (row >> shift) & 0x03;
                let (color, opaque) = match pair_code {
                    0 => (colour(backgrounds[0]), false),
                    1 => (colour(backgrounds[1]), true),
                    2 => (colour(backgrounds[2]), true),
                    _ => (ink, true),
                };
                for dx in 0..2u16 {
                    put(frame, cell.ox + pair * 2 + dx, cell.oy + dy, color, opaque);
                }
            }
        } else {
            for dx in 0..8u16 {
                let on = row & (0x80 >> dx) != 0;
                put(
                    frame,
                    cell.ox + dx,
                    cell.oy + dy,
                    if on { ink } else { bg },
                    on,
                );
            }
        }
    }
}

fn paint_bitmap_cell(
    frame: &mut Frame<'_>,
    cell: &Cell,
    bitmap_base: usize,
    screen_base: usize,
    bg0: u8,
    mcm: bool,
) {
    let bitmap = bitmap_base
        + usize::from(cell.row & 0xF8) * 40
        + usize::from(cell.row & 0x07)
        + usize::from(cell.col) * 8;
    let screen_byte =
        frame.bank[bank_index(screen_base + usize::from(cell.row) * 40 + usize::from(cell.col))];
    let hi = colour(screen_byte >> 4);
    let lo = colour(screen_byte & 0x0F);

    for dy in 0..8u16 {
        let row_bits = frame.bank[bank_index(bitmap + usize::from(dy))];
        if mcm {
            for pair in 0..4u16 {
                let shift = 6 - pair * 2;
                let pair_code = (row_bits >> shift) & 0x03;
                let (color, opaque) = match pair_code {
                    0 => (colour(bg0), false),
                    1 => (hi, true),
                    2 => (lo, true),
                    _ => (colour(cell.nibble), true),
                };
                for dx in 0..2u16 {
                    put(frame, cell.ox + pair * 2 + dx, cell.oy + dy, color, opaque);
                }
            }
        } else {
            for dx in 0..8u16 {
                let on = row_bits & (0x80 >> dx) != 0;
                put(
                    frame,
                    cell.ox + dx,
                    cell.oy + dy,
                    if on { hi } else { lo },
                    on,
                );
            }
        }
    }
}

fn plot_sprite(screen: &mut Framebuffer, fg: &[bool], hit: &mut SpriteHit<'_>, dot: &SpriteDot) {
    for dy in 0..dot.h {
        for dx in 0..dot.w {
            let x = dot.sx + dx;
            let y = dot.sy + dy;
            if x < 0 || y < 0 || x >= i32::from(hit.width) || y >= i32::from(hit.height) {
                continue;
            }
            let ux = x as u16;
            let uy = y as u16;
            let index = usize::from(uy) * usize::from(hit.width) + usize::from(ux);
            if fg[index] {
                *hit.sprite_bg |= dot.mask;
            }
            let prior = hit.plane[index];
            if prior != 0 {
                *hit.sprite_sprite |= prior | dot.mask;
            }
            hit.plane[index] |= dot.mask;
            if dot.behind && fg[index] {
                continue;
            }
            screen.set_pixel(ux, uy, dot.color);
        }
    }
}

fn put(frame: &mut Frame<'_>, x: u16, y: u16, color: u32, opaque: bool) {
    frame.screen.set_pixel(x, y, color);
    let index = usize::from(y) * usize::from(frame.width) + usize::from(x);
    if index < frame.fg.len() {
        frame.fg[index] = opaque;
    }
}

fn sprite_origin(cols_40: bool, rows_25: bool) -> (i32, i32) {
    let x = if cols_40 { 24 } else { 32 };
    let y = if rows_25 { 50 } else { 54 };
    (x, y)
}

fn bank_index(address: usize) -> usize {
    address & (BANK_LEN - 1)
}

fn colour(index: u8) -> u32 {
    PALETTE[usize::from(index & 0x0F)]
}

#[cfg(test)]
mod tests {
    use crate::Device;
    use crate::framebuffer::Framebuffer;

    use super::super::VicIi;
    use super::PALETTE;

    fn display_40x25(chip: &mut VicIi) {
        chip.write(0x11, 0x1B);
        chip.write(0x16, 0x08);
        chip.write(0x18, 0x14);
        chip.write(0x20, 0x00);
        chip.write(0x21, 0x00);
    }

    #[test]
    fn a_character_cell_and_a_sprite_pixel_appear() {
        let mut chip = VicIi::new();
        display_40x25(&mut chip);
        chip.write(0x27, 0x01);
        {
            let mut bank = chip.bank_mut();
            bank[0x0400] = 1;
            for row in 0..8 {
                bank[0x1000 + 8 + row] = 0xFF;
            }
            bank[0x07F8] = 2;
            bank[0x0080] = 0x80;
        }
        chip.color_mut()[0] = 0x01;
        chip.write(0x15, 0x01);
        chip.write(0x00, 32);
        chip.write(0x01, 50);

        let mut screen = Framebuffer::new(320, 200);
        chip.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[1]);
        assert_eq!(screen.get_pixel(7, 7), PALETTE[1]);
        assert_eq!(screen.get_pixel(8, 0), PALETTE[1]);
    }

    #[test]
    fn thirty_eight_columns_make_a_304_pixel_window() {
        let mut chip = VicIi::new();
        chip.write(0x11, 0x1B);
        chip.write(0x16, 0x00);
        assert_eq!(chip.window_size(), (304, 200));
        chip.write(0x11, 0x13);
        assert_eq!(chip.window_size(), (304, 192));
    }

    #[test]
    fn display_enable_clear_fills_with_border_colour() {
        let mut chip = VicIi::new();
        chip.write(0x11, 0x0B);
        chip.write(0x16, 0x08);
        chip.write(0x20, 0x02);
        let mut screen = Framebuffer::new(320, 200);
        chip.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[2]);
        assert_eq!(screen.get_pixel(160, 100), PALETTE[2]);
    }

    #[test]
    fn sprite_over_ink_sets_sprite_background_collision() {
        let mut chip = VicIi::new();
        display_40x25(&mut chip);
        chip.write(0x27, 0x01);
        {
            let mut bank = chip.bank_mut();
            bank[0x0400] = 1;
            for row in 0..8 {
                bank[0x1000 + 8 + row] = 0xFF;
            }
            bank[0x07F8] = 2;
            bank[0x0080] = 0x80;
        }
        chip.color_mut()[0] = 0x01;
        chip.write(0x15, 0x01);
        chip.write(0x00, 24);
        chip.write(0x01, 50);
        let mut screen = Framebuffer::new(320, 200);
        chip.paint(&mut screen);
        assert_eq!(chip.read(0x1F) & 0x01, 0x01);
    }

    #[test]
    fn extended_color_selects_background_from_the_name_byte() {
        let mut chip = VicIi::new();
        display_40x25(&mut chip);
        chip.write(0x11, 0x5B);
        chip.write(0x22, 0x02);
        {
            let mut bank = chip.bank_mut();
            bank[0x0400] = 0x40;
            for row in 0..8 {
                bank[0x1000 + row] = 0x00;
            }
        }
        chip.color_mut()[0] = 0x01;
        let mut screen = Framebuffer::new(320, 200);
        chip.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[2]);
    }

    #[test]
    fn bitmap_mode_uses_the_screen_nibbles() {
        let mut chip = VicIi::new();
        display_40x25(&mut chip);
        chip.write(0x11, 0x3B);
        chip.write(0x18, 0x18);
        {
            let mut bank = chip.bank_mut();
            bank[0x0400] = 0x10;
            for row in 0..8 {
                bank[0x2000 + row] = 0xFF;
            }
        }
        let mut screen = Framebuffer::new(320, 200);
        chip.paint(&mut screen);
        assert_eq!(screen.get_pixel(0, 0), PALETTE[1]);
        assert_eq!(screen.get_pixel(7, 7), PALETTE[1]);
    }
}
