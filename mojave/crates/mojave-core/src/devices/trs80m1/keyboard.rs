//! Model I keyboard matrix. Eight rows. No CONTROL key and no CAPS LOCK.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, HostKey, Keyboard};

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

fn place(key: HostKey) -> (u8, u8) {
    match key {
        HostKey::At => (0, 0),
        HostKey::A => (0, 1),
        HostKey::B => (0, 2),
        HostKey::C => (0, 3),
        HostKey::D => (0, 4),
        HostKey::E => (0, 5),
        HostKey::F => (0, 6),
        HostKey::G => (0, 7),
        HostKey::H => (1, 0),
        HostKey::I => (1, 1),
        HostKey::J => (1, 2),
        HostKey::K => (1, 3),
        HostKey::L => (1, 4),
        HostKey::M => (1, 5),
        HostKey::N => (1, 6),
        HostKey::O => (1, 7),
        HostKey::P => (2, 0),
        HostKey::Q => (2, 1),
        HostKey::R => (2, 2),
        HostKey::S => (2, 3),
        HostKey::T => (2, 4),
        HostKey::U => (2, 5),
        HostKey::V => (2, 6),
        HostKey::W => (2, 7),
        HostKey::X => (3, 0),
        HostKey::Y => (3, 1),
        HostKey::Z => (3, 2),
        HostKey::Digit0 => (4, 0),
        HostKey::Digit1 => (4, 1),
        HostKey::Digit2 => (4, 2),
        HostKey::Digit3 => (4, 3),
        HostKey::Digit4 => (4, 4),
        HostKey::Digit5 => (4, 5),
        HostKey::Digit6 => (4, 6),
        HostKey::Digit7 => (4, 7),
        HostKey::Digit8 => (5, 0),
        HostKey::Digit9 => (5, 1),
        HostKey::Colon => (5, 2),
        HostKey::Semicolon => (5, 3),
        HostKey::Comma => (5, 4),
        HostKey::Minus => (5, 5),
        HostKey::Period => (5, 6),
        HostKey::Slash => (5, 7),
        HostKey::Enter => (6, 0),
        HostKey::Clear | HostKey::Backspace => (6, 1),
        HostKey::Escape => (6, 2),
        HostKey::Up => (6, 3),
        HostKey::Down => (6, 4),
        HostKey::Left => (6, 5),
        HostKey::Right => (6, 6),
        HostKey::Space => (6, 7),
        HostKey::Shift => (7, 0),
    }
}

impl Keyboard for KeyMatrix {
    fn key_down(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        let (row, bit) = place(key);
        self.set_down(row, bit, true);
    }

    fn key_up(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        let (row, bit) = place(key);
        self.set_down(row, bit, false);
    }

    fn typed_char(&mut self, _ch: char) {}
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

    #[test]
    fn a_key_sets_bit_1_and_escape_is_break_and_a_typed_char_does_not() {
        use crate::{HostKey, Keyboard};

        let mut keys = KeyMatrix::new();
        let mut bus = Bus::new();
        bus.attach_memory(0x3800, 0x3C00, keys.clone()).unwrap();
        keys.key_down(HostKey::A.id());
        assert_eq!(bus.read(0x3801), 0x02);
        keys.key_up(HostKey::A.id());
        assert_eq!(bus.read(0x3801), 0);
        keys.key_down(HostKey::Escape.id());
        assert_eq!(bus.read(0x3840), 0x04);
        keys.key_down(HostKey::Backspace.id());
        keys.key_down(HostKey::Clear.id());
        assert_eq!(bus.read(0x3840), 0x06);
        keys.key_up(HostKey::Escape.id());
        keys.key_up(HostKey::Backspace.id());
        keys.key_up(HostKey::Clear.id());
        assert_eq!(bus.read(0x3840), 0);
        keys.key_down(0xFFFF);
        keys.typed_char('A');
        keys.typed_char('@');
        assert_eq!(bus.read(0x3801), 0);
        assert_eq!(bus.read(0x3880), 0);
    }
}
