//! Character bitmaps. Eight bytes per glyph at `(I << 8) + n * 8`.

use crate::SharedBus;

use super::display::Cell;

/// Eight row bytes of glyph `index` from the table at `i << 8`.
pub fn rows(bus: &SharedBus, i: u8, index: u8) -> [u8; 8] {
    let base = (u16::from(i) << 8).wrapping_add(u16::from(index & 0x3F) * 8);
    let mut bus = bus.borrow_mut();
    let mut rows = [0_u8; 8];
    for (offset, row) in rows.iter_mut().enumerate() {
        *row = bus.read(base.wrapping_add(offset as u16));
    }
    rows
}

/// Bitmap for a walked cell. Inverse flips every bit. Blank is eight zeros.
pub fn bitmap(bus: &SharedBus, i: u8, cell: Cell) -> [u8; 8] {
    match cell {
        Cell::Blank => [0; 8],
        Cell::Glyph { index, inverse } => {
            let mut rows = rows(bus, i, index);
            if inverse {
                for row in &mut rows {
                    *row ^= 0xFF;
                }
            }
            rows
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::machines::zx80::machine;

    use super::{bitmap, rows};
    use crate::devices::zx80::Cell;

    const I: u8 = 0x0E;
    const GLYPH_29: [u8; 8] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80];

    #[test]
    fn glyph_0_is_blank_and_glyph_29_reads_the_eight_bytes_at_0x0ee8() {
        let built = machine();
        let bus = built.bus();
        bus.borrow_mut().load(0x0EE8, &GLYPH_29);
        assert_eq!(rows(&bus, I, 0), [0; 8]);
        assert_eq!(rows(&bus, I, 29), GLYPH_29);
        assert_eq!(
            bitmap(
                &bus,
                I,
                Cell::Glyph {
                    index: 29,
                    inverse: false,
                }
            ),
            GLYPH_29
        );
        assert_eq!(
            bitmap(
                &bus,
                I,
                Cell::Glyph {
                    index: 29,
                    inverse: true,
                }
            ),
            [0xFE, 0xFD, 0xFB, 0xF7, 0xEF, 0xDF, 0xBF, 0x7F]
        );
        assert_eq!(bitmap(&bus, I, Cell::Blank), [0; 8]);
        assert_eq!(
            bitmap(
                &bus,
                I,
                Cell::Glyph {
                    index: 0,
                    inverse: false,
                }
            ),
            [0; 8]
        );
    }
}
