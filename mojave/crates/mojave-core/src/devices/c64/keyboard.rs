//! Host keys into the C64 CIA 1 matrix. Columns are port A; rows are port B.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::{HostKey, Keyboard};

/// Pressed keys by column. Bit `r` of `held[c]` means port-B bit `r` is down on column `c`.
#[derive(Clone)]
pub struct KeyMatrix {
    held: Rc<RefCell<[u8; 8]>>,
}

impl KeyMatrix {
    /// Every key up.
    pub fn new() -> Self {
        Self {
            held: Rc::new(RefCell::new([0; 8])),
        }
    }

    /// Clear every key.
    pub fn clear(&self) {
        *self.held.borrow_mut() = [0; 8];
    }

    /// Hold or release the key at port-A bit `col`, port-B bit `row`.
    pub fn set_down(&self, col: u8, row: u8, down: bool) {
        if col >= 8 || row >= 8 {
            return;
        }
        let mut held = self.held.borrow_mut();
        let mask = 1 << row;
        if down {
            held[usize::from(col)] |= mask;
        } else {
            held[usize::from(col)] &= !mask;
        }
    }

    /// Port-B levels for the driven port-A column byte (active low).
    pub fn rows_for(&self, columns: u8) -> u8 {
        let held = self.held.borrow();
        let mut rows = 0xFFu8;
        for col in 0..8u8 {
            if columns & (1 << col) == 0 {
                rows &= !held[usize::from(col)];
            }
        }
        rows
    }
}

impl Default for KeyMatrix {
    fn default() -> Self {
        Self::new()
    }
}

/// Translates [`HostKey`] edges into CIA 1 matrix cells.
#[derive(Clone)]
pub struct Bridge {
    keys: KeyMatrix,
    down: RefCell<BTreeSet<u16>>,
}

impl Bridge {
    /// Drive `keys` for the C64.
    pub fn new(keys: KeyMatrix) -> Self {
        Self {
            keys,
            down: RefCell::new(BTreeSet::new()),
        }
    }

    fn shift_held(down: &BTreeSet<u16>) -> bool {
        down.contains(&HostKey::Shift.id()) || down.contains(&HostKey::RightShift.id())
    }

    /// PC Shift+`=` / Shift+8 are `+` / `*`; keep host Shift off those C64 keys.
    fn suppress_shift(down: &BTreeSet<u16>) -> bool {
        Self::shift_held(down)
            && (down.contains(&HostKey::Equals.id())
                || down.contains(&HostKey::Plus.id())
                || down.contains(&HostKey::Asterisk.id()))
    }

    fn sync(&self) {
        self.keys.clear();
        let down = self.down.borrow();
        let shift = Self::shift_held(&down);
        let suppress_shift = Self::suppress_shift(&down);
        for id in down.iter().copied() {
            let Some(key) = HostKey::from_id(id) else {
                continue;
            };
            if suppress_shift && matches!(key, HostKey::Shift | HostKey::RightShift) {
                continue;
            }
            for &(col, row) in cells(key, shift) {
                self.keys.set_down(col, row, true);
            }
        }
    }
}

/// Matrix cells for `key`. `shift` is whether a host shift key is down.
fn cells(key: HostKey, shift: bool) -> &'static [(u8, u8)] {
    match key {
        HostKey::Backspace => &[(0, 0)],
        HostKey::Enter => &[(0, 1)],
        HostKey::Right => &[(0, 2)],
        HostKey::Left => &[(1, 7), (0, 2)],
        HostKey::F1 => &[(0, 4)],
        HostKey::F3 => &[(0, 5)],
        HostKey::Down => &[(0, 7)],
        HostKey::Up => &[(1, 7), (0, 7)],
        HostKey::Digit3 => &[(1, 0)],
        HostKey::W => &[(1, 1)],
        HostKey::A => &[(1, 2)],
        HostKey::Digit4 => &[(1, 3)],
        HostKey::Z => &[(1, 4)],
        HostKey::S => &[(1, 5)],
        HostKey::E => &[(1, 6)],
        HostKey::Shift => &[(1, 7)],
        HostKey::Digit5 => &[(2, 0)],
        HostKey::R => &[(2, 1)],
        HostKey::D => &[(2, 2)],
        HostKey::Digit6 => &[(2, 3)],
        HostKey::C => &[(2, 4)],
        HostKey::F => &[(2, 5)],
        HostKey::T => &[(2, 6)],
        HostKey::X => &[(2, 7)],
        HostKey::Digit7 => &[(3, 0)],
        HostKey::Y => &[(3, 1)],
        HostKey::G => &[(3, 2)],
        HostKey::Digit8 => &[(3, 3)],
        HostKey::B => &[(3, 4)],
        HostKey::H => &[(3, 5)],
        HostKey::U => &[(3, 6)],
        HostKey::V => &[(3, 7)],
        HostKey::Digit9 => &[(4, 0)],
        HostKey::I => &[(4, 1)],
        HostKey::J => &[(4, 2)],
        HostKey::Digit0 => &[(4, 3)],
        HostKey::M => &[(4, 4)],
        HostKey::K => &[(4, 5)],
        HostKey::O => &[(4, 6)],
        HostKey::N => &[(4, 7)],
        HostKey::Plus => &[(5, 0)],
        HostKey::P => &[(5, 1)],
        HostKey::L => &[(5, 2)],
        HostKey::Minus => &[(5, 3)],
        HostKey::Period => &[(5, 4)],
        HostKey::Colon => &[(5, 5)],
        HostKey::At => &[(5, 6)],
        HostKey::Comma => &[(5, 7)],
        HostKey::Asterisk => &[(6, 1)],
        HostKey::Semicolon => &[(6, 2)],
        HostKey::Clear => &[(6, 3)],
        HostKey::RightShift => &[(6, 4)],
        HostKey::Equals => {
            if shift {
                &[(5, 0)] // PC Shift+= → C64 +
            } else {
                &[(6, 5)]
            }
        }
        HostKey::Slash => &[(6, 7)],
        HostKey::Digit1 => &[(7, 0)],
        HostKey::Control => &[(7, 2)],
        HostKey::Digit2 => &[(7, 3)],
        HostKey::Space => &[(7, 4)],
        HostKey::CapsLock => &[(7, 5)], // Commodore key
        HostKey::Q => &[(7, 6)],
        HostKey::Escape => &[(7, 7)],
        // PC ' → Shift+7; PC " (Shift+quote) → digit 2 with host Shift already down.
        HostKey::Quote => {
            if shift {
                &[(7, 3)]
            } else {
                &[(1, 7), (3, 0)]
            }
        }
        HostKey::F2 => &[],
    }
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        if HostKey::from_id(key)
            .is_none_or(|k| cells(k, false).is_empty() && cells(k, true).is_empty())
        {
            return;
        }
        self.down.borrow_mut().insert(key);
        self.sync();
    }

    fn key_up(&mut self, key: u16) {
        if HostKey::from_id(key)
            .is_none_or(|k| cells(k, false).is_empty() && cells(k, true).is_empty())
        {
            return;
        }
        self.down.borrow_mut().remove(&key);
        self.sync();
    }

    fn typed_char(&mut self, _ch: char) {}
}

#[cfg(test)]
mod tests {
    use crate::{HostKey, Keyboard};

    use super::{Bridge, KeyMatrix};

    #[test]
    fn a_host_a_clears_the_matching_row_bit_on_its_column() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.key_down(HostKey::A.id());
        assert_eq!(keys.rows_for(0xFD), !0x04);
        bridge.key_up(HostKey::A.id());
        assert_eq!(keys.rows_for(0xFD), 0xFF);
        bridge.key_down(HostKey::Escape.id());
        assert_eq!(keys.rows_for(0x7F), !0x80);
    }

    #[test]
    fn a_typed_character_does_not_press_a_key() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.typed_char('A');
        assert_eq!(keys.rows_for(0x00), 0xFF);
    }

    #[test]
    fn releasing_a_digit_clears_its_row_zero_cell() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.key_down(HostKey::Digit5.id());
        assert_eq!(keys.rows_for(0xFB), !0x01);
        bridge.key_up(HostKey::Digit5.id());
        assert_eq!(keys.rows_for(0xFB), 0xFF);
        bridge.key_down(HostKey::A.id());
        assert_eq!(keys.rows_for(0xFD), !0x04);
        assert_eq!(keys.rows_for(0xFB), 0xFF);
    }

    #[test]
    fn quote_alone_is_shift_7_and_shift_quote_is_shift_2() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.key_down(HostKey::Quote.id());
        // Shift on PA1/PB7, 7 on PA3/PB0.
        assert_eq!(keys.rows_for(0xFD), !0x80);
        assert_eq!(keys.rows_for(0xF7), !0x01);
        bridge.key_up(HostKey::Quote.id());

        bridge.key_down(HostKey::Shift.id());
        bridge.key_down(HostKey::Quote.id());
        assert_eq!(keys.rows_for(0xFD), !0x80);
        assert_eq!(keys.rows_for(0x7F), !0x08); // digit 2
        bridge.key_up(HostKey::Quote.id());
        bridge.key_up(HostKey::Shift.id());
    }

    #[test]
    fn shift_equals_presses_plus_without_shift() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.key_down(HostKey::Shift.id());
        bridge.key_down(HostKey::Equals.id());
        assert_eq!(keys.rows_for(0xDF), !0x01); // +
        assert_eq!(keys.rows_for(0xFD), 0xFF); // left shift suppressed
    }
}
