//! Sinclair 8×5 keyboard. Bits 0–4. No frontend types.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const COLUMNS: u8 = 0x1F;

struct Chord {
    rows: [u8; 8],
    unseen: u8,
}

struct Rows {
    held: [u8; 8],
    typed: VecDeque<Chord>,
}

/// Stores which keys are down. A scan ORs every row whose address line is low.
#[derive(Clone)]
pub struct KeyMatrix {
    rows: Rc<RefCell<Rows>>,
}

impl KeyMatrix {
    /// Every key up.
    pub fn new() -> Self {
        Self {
            rows: Rc::new(RefCell::new(Rows {
                held: [0; 8],
                typed: VecDeque::new(),
            })),
        }
    }

    /// Hold or release one key. `row` is 0–7 (A8–A15) and `bit` is 0–4.
    pub fn set_down(&self, row: u8, bit: u8, down: bool) {
        if row >= 8 || bit >= 5 {
            return;
        }
        let mask = 1 << bit;
        let mut rows = self.rows.borrow_mut();
        let index = usize::from(row);
        if down {
            rows.held[index] |= mask;
        } else {
            rows.held[index] &= !mask;
        }
    }

    /// Queue a typed chord. A second character waits until the guest has scanned this one.
    pub fn type_chord(&self, bits: [u8; 8]) {
        let mut unseen = 0;
        for (index, row) in bits.iter().enumerate() {
            if *row != 0 {
                unseen |= 1u8 << index;
            }
        }
        if unseen == 0 {
            return;
        }
        self.rows
            .borrow_mut()
            .typed
            .push_back(Chord { rows: bits, unseen });
    }

    /// Bits 0–4 set where a key is down on a selected row.
    pub fn pressed(&self, high: u8) -> u8 {
        let mut rows = self.rows.borrow_mut();
        let typed = rows.typed.front().map(|chord| chord.rows);
        let mut pressed = 0;
        for row in 0..8 {
            if (high & (1 << row)) == 0 {
                pressed |= rows.held[row];
                if let Some(typed) = typed {
                    pressed |= typed[row];
                }
            }
        }
        let selected = !high;
        if selected.count_ones() == 1 {
            let scanned = rows.typed.front_mut().is_some_and(|chord| {
                chord.unseen &= high;
                chord.unseen == 0
            });
            if scanned {
                rows.typed.pop_front();
            }
        }
        pressed & COLUMNS
    }

    /// Every key up.
    pub fn reset(&self) {
        let mut rows = self.rows.borrow_mut();
        rows.held = [0; 8];
        rows.typed.clear();
    }
}

impl Default for KeyMatrix {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::KeyMatrix;

    #[test]
    fn unused_bits_and_a_release_leave_the_row_clear() {
        let keys = KeyMatrix::new();
        keys.set_down(0, 3, true);
        keys.set_down(0, 5, true);
        assert_eq!(keys.pressed(0xFE), 0x08);
        keys.set_down(0, 3, false);
        assert_eq!(keys.pressed(0xFE), 0);
        keys.set_down(0, 3, true);
        keys.reset();
        assert_eq!(keys.pressed(0xFE), 0);
    }

    #[test]
    fn a_typed_chord_survives_an_all_rows_read_and_drops_after_one_scan() {
        let keys = KeyMatrix::new();
        let mut bits = [0u8; 8];
        bits[0] = 0x08;
        keys.type_chord(bits);
        assert_eq!(keys.pressed(0x00), 0x08);
        assert_eq!(keys.pressed(0x00), 0x08);
        assert_eq!(keys.pressed(0xFE), 0x08);
        assert_eq!(keys.pressed(0xFE), 0);

        bits[0] = 0x10;
        bits[5] = 0x01;
        keys.type_chord(bits);
        assert_eq!(keys.pressed(0xFE), 0x10);
        assert_eq!(keys.pressed(0xFE), 0x10);
        assert_eq!(keys.pressed(0xDF), 0x01);
        assert_eq!(keys.pressed(0xFE), 0);
        assert_eq!(keys.pressed(0xDF), 0);
    }
}
