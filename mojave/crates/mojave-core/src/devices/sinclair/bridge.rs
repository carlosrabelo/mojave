//! Host keys into the Sinclair matrix. The matrix itself has no frontend types.

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::{HostKey, Keyboard};

use super::KeyMatrix;

/// Translates [`HostKey`] edges into row bits.
#[derive(Clone)]
pub struct Bridge {
    keys: KeyMatrix,
    down: RefCell<BTreeSet<u16>>,
}

impl Bridge {
    /// Drive `keys` for the ZX-80.
    pub fn zx80(keys: KeyMatrix) -> Self {
        Self::new(keys)
    }

    /// Drive `keys` for the ZX-81.
    pub fn zx81(keys: KeyMatrix) -> Self {
        Self::new(keys)
    }

    /// Drive `keys` for the ZX Spectrum. Same physical matrix as the ZX-80.
    pub fn zxspectrum(keys: KeyMatrix) -> Self {
        Self::new(keys)
    }

    fn new(keys: KeyMatrix) -> Self {
        Self {
            keys,
            down: RefCell::new(BTreeSet::new()),
        }
    }

    fn sync(&self) {
        for &(row, bit) in CELLS {
            self.keys.set_down(row, bit, false);
        }
        for id in self.down.borrow().iter().copied() {
            let Some(key) = HostKey::from_id(id) else {
                continue;
            };
            for &(row, bit) in place(key) {
                self.keys.set_down(row, bit, true);
            }
        }
    }
}

/// Every cell `place` can touch. Cleared before each sync.
const CELLS: &[(u8, u8)] = &[
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (0, 4),
    (1, 0),
    (1, 1),
    (1, 2),
    (1, 3),
    (1, 4),
    (2, 0),
    (2, 1),
    (2, 2),
    (2, 3),
    (2, 4),
    (3, 0),
    (3, 1),
    (3, 2),
    (3, 3),
    (3, 4),
    (4, 0),
    (4, 1),
    (4, 2),
    (4, 3),
    (4, 4),
    (5, 0),
    (5, 1),
    (5, 2),
    (5, 3),
    (5, 4),
    (6, 0),
    (6, 1),
    (6, 2),
    (6, 3),
    (6, 4),
    (7, 0),
    (7, 1),
    (7, 2),
    (7, 3),
    (7, 4),
];

fn place(key: HostKey) -> &'static [(u8, u8)] {
    match key {
        HostKey::Shift | HostKey::RightShift => &[(0, 0)],
        HostKey::Z => &[(0, 1)],
        HostKey::X => &[(0, 2)],
        HostKey::C => &[(0, 3)],
        HostKey::V => &[(0, 4)],
        HostKey::A => &[(1, 0)],
        HostKey::S => &[(1, 1)],
        HostKey::D => &[(1, 2)],
        HostKey::F => &[(1, 3)],
        HostKey::G => &[(1, 4)],
        HostKey::Q => &[(2, 0)],
        HostKey::W => &[(2, 1)],
        HostKey::E => &[(2, 2)],
        HostKey::R => &[(2, 3)],
        HostKey::T => &[(2, 4)],
        HostKey::Digit1 => &[(3, 0)],
        HostKey::Digit2 => &[(3, 1)],
        HostKey::Digit3 => &[(3, 2)],
        HostKey::Digit4 => &[(3, 3)],
        HostKey::Digit5 => &[(3, 4)],
        HostKey::Digit0 => &[(4, 0)],
        HostKey::Digit9 => &[(4, 1)],
        HostKey::Digit8 => &[(4, 2)],
        HostKey::Digit7 => &[(4, 3)],
        HostKey::Digit6 => &[(4, 4)],
        HostKey::P => &[(5, 0)],
        HostKey::O => &[(5, 1)],
        HostKey::I => &[(5, 2)],
        HostKey::U => &[(5, 3)],
        HostKey::Y => &[(5, 4)],
        HostKey::Enter => &[(6, 0)],
        HostKey::L => &[(6, 1)],
        HostKey::K => &[(6, 2)],
        HostKey::J => &[(6, 3)],
        HostKey::H => &[(6, 4)],
        HostKey::Space => &[(7, 0)],
        HostKey::Period => &[(7, 1)],
        HostKey::M => &[(7, 2)],
        HostKey::N => &[(7, 3)],
        HostKey::B => &[(7, 4)],
        // SHIFT chords held while the host edit key is down.
        HostKey::Backspace => &[(0, 0), (4, 0)],
        HostKey::Left => &[(0, 0), (3, 4)],
        HostKey::Down => &[(0, 0), (4, 4)],
        HostKey::Up => &[(0, 0), (4, 3)],
        HostKey::Right => &[(0, 0), (4, 2)],
        HostKey::Clear => &[(0, 0), (3, 0)],
        _ => &[],
    }
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| place(k).is_empty()) {
            return;
        }
        self.down.borrow_mut().insert(key);
        self.sync();
    }

    fn key_up(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| place(k).is_empty()) {
            return;
        }
        self.down.borrow_mut().remove(&key);
        self.sync();
    }

    fn typed_char(&mut self, ch: char) {
        let _ = ch;
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::sinclair::KeyMatrix;
    use crate::{HostKey, Keyboard};

    use super::Bridge;

    #[test]
    fn z_is_bit_1_on_a8_and_escape_is_ignored() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::zx81(keys.clone());
        bridge.key_down(HostKey::Z.id());
        assert_eq!(keys.pressed(0xFE), 0x02);
        bridge.key_down(HostKey::Escape.id());
        bridge.key_down(0xFFFF);
        assert_eq!(keys.pressed(0xFE), 0x02);
        bridge.key_up(HostKey::Z.id());
        assert_eq!(keys.pressed(0xFE), 0);
        bridge.key_down(HostKey::RightShift.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
    }

    #[test]
    fn a_typed_quote_leaves_shift_and_q_held() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::zx81(keys.clone());
        bridge.typed_char('"');
        bridge.typed_char(';');
        bridge.typed_char('z');
        assert_eq!(keys.pressed(0x00), 0);
        bridge.key_down(HostKey::Shift.id());
        bridge.key_down(HostKey::Q.id());
        bridge.typed_char('"');
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xFB), 0x01);
        assert!(!bridge.accepts_text_char('"'));
        assert!(!bridge.accepts_text_char('a'));
    }

    #[test]
    fn backspace_holds_shift_and_0_until_release() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::zx81(keys.clone());
        bridge.key_down(HostKey::Backspace.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0x01);
        bridge.key_up(HostKey::Backspace.id());
        assert_eq!(keys.pressed(0xFE), 0);
        assert_eq!(keys.pressed(0xEF), 0);
    }

    #[test]
    fn arrows_and_clear_hold_shift_chords() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::zx81(keys.clone());
        bridge.key_down(HostKey::Left.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xF7), 0x10);
        bridge.key_up(HostKey::Left.id());

        bridge.key_down(HostKey::Down.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0x10);
        bridge.key_up(HostKey::Down.id());

        bridge.key_down(HostKey::Up.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0x08);
        bridge.key_up(HostKey::Up.id());

        bridge.key_down(HostKey::Right.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0x04);
        bridge.key_up(HostKey::Right.id());

        bridge.key_down(HostKey::Clear.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xF7), 0x01);
        bridge.key_up(HostKey::Clear.id());
        assert_eq!(keys.pressed(0xFE), 0);
    }

    #[test]
    fn releasing_backspace_keeps_physical_shift_down() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::zx81(keys.clone());
        bridge.key_down(HostKey::Shift.id());
        bridge.key_down(HostKey::Backspace.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0x01);
        bridge.key_up(HostKey::Backspace.id());
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xEF), 0);
    }
}
