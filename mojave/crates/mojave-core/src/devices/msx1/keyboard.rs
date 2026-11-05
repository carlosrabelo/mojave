//! Host keys into the MSX PPI matrix. Rows are port C; columns are port B.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::{HostKey, Keyboard};

const ROW_COUNT: usize = 11;

/// Pressed keys by row. Bit `b` of `held[r]` means port-B bit `b` is down on row `r`.
#[derive(Clone)]
pub struct KeyMatrix {
    held: Rc<RefCell<[u8; ROW_COUNT]>>,
}

impl KeyMatrix {
    /// Every key up.
    pub fn new() -> Self {
        Self {
            held: Rc::new(RefCell::new([0; ROW_COUNT])),
        }
    }

    /// Clear every key.
    pub fn clear(&self) {
        *self.held.borrow_mut() = [0; ROW_COUNT];
    }

    /// Hold or release the key at row `row`, port-B bit `bit`.
    pub fn set_down(&self, row: u8, bit: u8, down: bool) {
        if usize::from(row) >= ROW_COUNT || bit >= 8 {
            return;
        }
        let mut held = self.held.borrow_mut();
        let mask = 1 << bit;
        if down {
            held[usize::from(row)] |= mask;
        } else {
            held[usize::from(row)] &= !mask;
        }
    }

    /// Port-B levels for keyboard row `row` (active low). Rows above 10 are idle.
    pub fn row_byte(&self, row: u8) -> u8 {
        let index = usize::from(row);
        if index >= ROW_COUNT {
            return 0xFF;
        }
        !self.held.borrow()[index]
    }
}

impl Default for KeyMatrix {
    fn default() -> Self {
        Self::new()
    }
}

/// Translates [`HostKey`] edges into MSX matrix cells.
#[derive(Clone)]
pub struct Bridge {
    keys: KeyMatrix,
    down: RefCell<BTreeSet<u16>>,
}

impl Bridge {
    /// Drive `keys` for the MSX1.
    pub fn new(keys: KeyMatrix) -> Self {
        Self {
            keys,
            down: RefCell::new(BTreeSet::new()),
        }
    }

    fn sync(&self) {
        self.keys.clear();
        let down = self.down.borrow();
        for id in down.iter().copied() {
            let Some(key) = HostKey::from_id(id) else {
                continue;
            };
            for &(row, bit) in cells(key) {
                self.keys.set_down(row, bit, true);
            }
        }
    }
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        self.down.borrow_mut().insert(key);
        self.sync();
    }

    fn key_up(&mut self, key: u16) {
        self.down.borrow_mut().remove(&key);
        self.sync();
    }

    fn typed_char(&mut self, _ch: char) {}
}

/// Matrix cells `(row, port-B bit)` for `key`.
fn cells(key: HostKey) -> &'static [(u8, u8)] {
    match key {
        HostKey::Digit0 => &[(0, 0)],
        HostKey::Digit1 => &[(0, 1)],
        HostKey::Digit2 => &[(0, 2)],
        HostKey::Digit3 => &[(0, 3)],
        HostKey::Digit4 => &[(0, 4)],
        HostKey::Digit5 => &[(0, 5)],
        HostKey::Digit6 => &[(0, 6)],
        HostKey::Digit7 => &[(0, 7)],
        HostKey::Digit8 => &[(1, 0)],
        HostKey::Digit9 => &[(1, 1)],
        HostKey::Minus => &[(1, 2)],
        HostKey::Equals => &[(1, 3)],
        // \ [ ] ;
        HostKey::Semicolon => &[(1, 7)],
        HostKey::Quote => &[(2, 0)],
        HostKey::Comma => &[(2, 2)],
        HostKey::Period => &[(2, 3)],
        HostKey::Slash => &[(2, 4)],
        HostKey::A => &[(2, 6)],
        HostKey::B => &[(2, 7)],
        HostKey::C => &[(3, 0)],
        HostKey::D => &[(3, 1)],
        HostKey::E => &[(3, 2)],
        HostKey::F => &[(3, 3)],
        HostKey::G => &[(3, 4)],
        HostKey::H => &[(3, 5)],
        HostKey::I => &[(3, 6)],
        HostKey::J => &[(3, 7)],
        HostKey::K => &[(4, 0)],
        HostKey::L => &[(4, 1)],
        HostKey::M => &[(4, 2)],
        HostKey::N => &[(4, 3)],
        HostKey::O => &[(4, 4)],
        HostKey::P => &[(4, 5)],
        HostKey::Q => &[(4, 6)],
        HostKey::R => &[(4, 7)],
        HostKey::S => &[(5, 0)],
        HostKey::T => &[(5, 1)],
        HostKey::U => &[(5, 2)],
        HostKey::V => &[(5, 3)],
        HostKey::W => &[(5, 4)],
        HostKey::X => &[(5, 5)],
        HostKey::Y => &[(5, 6)],
        HostKey::Z => &[(5, 7)],
        HostKey::Shift | HostKey::RightShift => &[(6, 0)],
        HostKey::Control => &[(6, 1)],
        HostKey::CapsLock => &[(6, 3)],
        HostKey::F1 => &[(6, 5)],
        HostKey::F2 => &[(6, 6)],
        HostKey::F3 => &[(6, 7)],
        HostKey::Escape => &[(7, 2)],
        HostKey::Backspace => &[(7, 5)],
        HostKey::Enter => &[(7, 7)],
        HostKey::Space => &[(8, 0)],
        HostKey::Clear => &[(8, 1)], // HOME
        HostKey::Left => &[(8, 4)],
        HostKey::Up => &[(8, 5)],
        HostKey::Down => &[(8, 6)],
        HostKey::Right => &[(8, 7)],
        HostKey::Plus => &[(10, 5)],
        HostKey::Asterisk => &[(9, 1)],
        HostKey::At | HostKey::Colon => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::KeyMatrix;

    #[test]
    fn a_held_key_clears_its_bit_on_the_row() {
        let keys = KeyMatrix::new();
        assert_eq!(keys.row_byte(0), 0xFF);
        keys.set_down(0, 0, true); // digit 0
        assert_eq!(keys.row_byte(0), 0xFE);
        keys.set_down(0, 0, false);
        assert_eq!(keys.row_byte(0), 0xFF);
    }
}
