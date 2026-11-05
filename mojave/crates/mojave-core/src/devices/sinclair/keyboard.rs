//! Sinclair 8×5 keyboard. Bits 0–4. No frontend types.

use std::cell::RefCell;
use std::rc::Rc;

const COLUMNS: u8 = 0x1F;

struct Rows {
    held: [u8; 8],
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
            rows: Rc::new(RefCell::new(Rows { held: [0; 8] })),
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

    /// Bits 0–4 set where a key is down on a selected row.
    pub fn pressed(&self, high: u8) -> u8 {
        let rows = self.rows.borrow();
        let mut pressed = 0;
        for row in 0..8 {
            if (high & (1 << row)) == 0 {
                pressed |= rows.held[row];
            }
        }
        pressed & COLUMNS
    }

    /// Every key up.
    pub fn reset(&self) {
        self.rows.borrow_mut().held = [0; 8];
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
}
