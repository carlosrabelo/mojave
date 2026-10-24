//! Display-file walker. `D_FILE` at `0x400C` names the first `HALT`.

use crate::SharedBus;

/// System variable holding the display-file address.
pub const D_FILE: u16 = 0x400C;

/// Line delimiter and the byte that starts the file.
pub const HALT: u8 = 0x76;

const COLUMNS: usize = 32;
const ROWS: usize = 24;
const RAM: u16 = 0x4000;
const RAM_END: u16 = 0x4400;
const MIRROR: u16 = 0xC000;
const MIRROR_END: u16 = 0xC400;

/// One column in a text row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    /// Bit 6 clear. Bits 0–5 select the glyph. Bit 7 inverts it.
    Glyph { index: u8, inverse: bool },
    /// Bit 6 set (and not `HALT`), or padding after a short line.
    Blank,
}

/// One step of the walk: a column, or the `HALT` that ended the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Cell(Cell),
    Delimiter,
}

/// Walk the display file named by `D_FILE`. Missing or unmapped files are empty.
pub fn walk(bus: &SharedBus) -> Vec<Item> {
    let mut bus = bus.borrow_mut();
    let lo = bus.read(D_FILE);
    let hi = bus.read(D_FILE + 1);
    let mut address = u16::from_le_bytes([lo, hi]);
    if !in_ram(address) || bus.read(address) != HALT {
        return Vec::new();
    }
    address = address.wrapping_add(1);

    let mut items = Vec::new();
    for _ in 0..ROWS {
        if !in_ram(address) {
            break;
        }
        let mut line = [Cell::Blank; COLUMNS];
        let mut columns = 0;
        let mut closed = false;
        loop {
            if !in_ram(address) {
                break;
            }
            let byte = bus.read(address);
            address = address.wrapping_add(1);
            if byte == HALT {
                closed = true;
                break;
            }
            if columns < COLUMNS {
                line[columns] = cell(byte);
                columns += 1;
            }
        }
        if !closed {
            break;
        }
        items.extend(line.into_iter().map(Item::Cell));
        items.push(Item::Delimiter);
    }
    items
}

fn in_ram(address: u16) -> bool {
    (RAM..RAM_END).contains(&address) || (MIRROR..MIRROR_END).contains(&address)
}

fn cell(byte: u8) -> Cell {
    if byte & 0x40 != 0 {
        Cell::Blank
    } else {
        Cell::Glyph {
            index: byte & 0x3F,
            inverse: byte & 0x80 != 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::machines::zx80::machine;

    use super::{Cell, D_FILE, HALT, Item, walk};

    const SPACE: u8 = 0x00;

    fn load_file(start: u16, file: &[u8]) -> crate::Machine<Box<dyn crate::Cpu>> {
        let built = machine();
        let bus = built.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.write(D_FILE, start.to_le_bytes()[0]);
            bus.write(D_FILE + 1, start.to_le_bytes()[1]);
            bus.load(start, file);
        }
        built
    }

    fn spaces(count: usize) -> Vec<u8> {
        let mut file = vec![HALT];
        file.extend(std::iter::repeat_n(SPACE, count));
        file.push(HALT);
        file
    }

    #[test]
    fn d_file_halt_32_spaces_halt_is_one_blank_row_and_a_delimiter() {
        let built = load_file(0x4010, &spaces(32));
        let items = walk(&built.bus());
        let space = Item::Cell(Cell::Glyph {
            index: 0,
            inverse: false,
        });
        let mut expected = vec![space; 32];
        expected.push(Item::Delimiter);
        assert_eq!(items, expected);
    }

    #[test]
    fn a_short_line_pads_blank_columns_before_the_delimiter() {
        let built = load_file(0x4010, &spaces(3));
        let items = walk(&built.bus());
        let space = Item::Cell(Cell::Glyph {
            index: 0,
            inverse: false,
        });
        let mut expected = vec![space; 3];
        expected.extend(std::iter::repeat_n(Item::Cell(Cell::Blank), 29));
        expected.push(Item::Delimiter);
        assert_eq!(items, expected);
    }

    #[test]
    fn d_file_outside_ram_or_without_a_leading_halt_is_empty() {
        let built = machine();
        let bus = built.bus();
        assert!(walk(&bus).is_empty());
        {
            let mut bus = bus.borrow_mut();
            bus.write(D_FILE, 0x00);
            bus.write(D_FILE + 1, 0x00);
            bus.write(0x4000, HALT);
        }
        assert!(walk(&bus).is_empty());
        {
            let mut bus = bus.borrow_mut();
            bus.write(D_FILE, 0x10);
            bus.write(D_FILE + 1, 0x40);
            bus.write(0x4010, SPACE);
            bus.write(0x4011, HALT);
        }
        assert!(walk(&bus).is_empty());
    }

    #[test]
    fn the_mirror_pointer_walks_the_same_ram_and_decodes_bit_6_and_bit_7() {
        let built = machine();
        let bus = built.bus();
        {
            let mut bus = bus.borrow_mut();
            bus.write(D_FILE, 0x10);
            bus.write(D_FILE + 1, 0xC0);
            bus.load(0x4010, &[HALT, 0x80, 0x41, 0x01, HALT]);
        }
        let items = walk(&bus);
        assert_eq!(
            &items[..4],
            &[
                Item::Cell(Cell::Glyph {
                    index: 0,
                    inverse: true,
                }),
                Item::Cell(Cell::Blank),
                Item::Cell(Cell::Glyph {
                    index: 1,
                    inverse: false,
                }),
                Item::Cell(Cell::Blank),
            ]
        );
        assert_eq!(items[31], Item::Cell(Cell::Blank));
        assert_eq!(items[32], Item::Delimiter);
        assert_eq!(items.len(), 33);
    }
}
