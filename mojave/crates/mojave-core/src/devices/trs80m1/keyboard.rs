//! Model I keyboard matrix. Eight rows. No CONTROL key and no CAPS LOCK.

use std::cell::RefCell;
use std::rc::Rc;

use crate::Device;

/// Bits that exist on each row. Row 3 is X Y Z. Row 7 is SHIFT.
const LIVE: [u8; 8] = [0xFF, 0xFF, 0xFF, 0x07, 0xFF, 0xFF, 0xFF, 0x01];

struct Rows {
    bits: [u8; 8],
}

/// Stores which keys are down. A read ORs every selected row.
#[derive(Clone)]
pub struct KeyMatrix {
    rows: Rc<RefCell<Rows>>,
}

impl KeyMatrix {
    /// Every key up.
    pub fn new() -> Self {
        Self {
            rows: Rc::new(RefCell::new(Rows { bits: [0; 8] })),
        }
    }

    /// Hold or release one key. `row` is 0–7 and `bit` is 0–7. Unused bits stay clear.
    pub fn set_down(&mut self, row: u8, bit: u8, down: bool) {
        if row >= 8 || bit >= 8 {
            return;
        }
        let mask = LIVE[usize::from(row)] & (1 << bit);
        if mask == 0 {
            return;
        }
        let mut rows = self.rows.borrow_mut();
        if down {
            rows.bits[usize::from(row)] |= mask;
        } else {
            rows.bits[usize::from(row)] &= !mask;
        }
    }
}

impl Default for KeyMatrix {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for KeyMatrix {
    fn read(&mut self, address: u16) -> u8 {
        let select = address as u8;
        let rows = self.rows.borrow();
        let mut value = 0;
        for row in 0..8 {
            if (select & (1 << row)) != 0 {
                value |= rows.bits[row];
            }
        }
        value
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        self.rows.borrow_mut().bits = [0; 8];
    }

    fn is_read_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::{Bus, Device};

    use super::KeyMatrix;

    #[test]
    fn address_3801_with_a_held_sets_bit_1_and_the_mirror_matches() {
        let mut keys = KeyMatrix::new();
        let mut bus = Bus::new();
        bus.attach_memory(0x3800, 0x3C00, keys.clone()).unwrap();
        assert_eq!(bus.read(0x3801), 0);
        keys.set_down(0, 1, true);
        assert_eq!(bus.read(0x3801), 0x02);
        assert_eq!(bus.read(0x3901), 0x02);
        assert_eq!(bus.read(0x3A01), 0x02);
        assert_eq!(bus.read(0x3B01), 0x02);
        assert_eq!(bus.read(0x3800), 0);
        keys.set_down(1, 0, true);
        assert_eq!(bus.read(0x3802), 0x01);
        assert_eq!(bus.read(0x3803), 0x03);
        bus.write(0x3801, 0xFF);
        assert_eq!(bus.read(0x3801), 0x02);
        keys.set_down(0, 1, false);
        assert_eq!(bus.read(0x3801), 0);
        Device::reset(&mut keys);
        assert_eq!(bus.read(0x3802), 0);
    }

    #[test]
    fn unused_bits_on_the_letter_and_shift_rows_stay_clear() {
        let mut keys = KeyMatrix::new();
        keys.set_down(3, 2, true);
        keys.set_down(3, 3, true);
        keys.set_down(7, 0, true);
        keys.set_down(7, 1, true);
        assert_eq!(keys.read(0x0008), 0x04);
        assert_eq!(keys.read(0x0080), 0x01);
        assert_eq!(keys.read(0x0088), 0x05);
    }
}
