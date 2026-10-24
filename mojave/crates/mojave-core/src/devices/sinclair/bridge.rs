//! Host keys into the Sinclair matrix. The matrix itself has no frontend types.

use crate::{HostKey, Keyboard};

use super::KeyMatrix;

/// Translates [`HostKey`] edges into row bits.
#[derive(Clone)]
pub struct Bridge {
    keys: KeyMatrix,
}

impl Bridge {
    /// Drive `keys`.
    pub fn new(keys: KeyMatrix) -> Self {
        Self { keys }
    }
}

fn place(key: HostKey) -> Option<(u8, u8)> {
    Some(match key {
        HostKey::Shift | HostKey::RightShift => (0, 0),
        HostKey::Z => (0, 1),
        HostKey::X => (0, 2),
        HostKey::C => (0, 3),
        HostKey::V => (0, 4),
        HostKey::A => (1, 0),
        HostKey::S => (1, 1),
        HostKey::D => (1, 2),
        HostKey::F => (1, 3),
        HostKey::G => (1, 4),
        HostKey::Q => (2, 0),
        HostKey::W => (2, 1),
        HostKey::E => (2, 2),
        HostKey::R => (2, 3),
        HostKey::T => (2, 4),
        HostKey::Digit1 => (3, 0),
        HostKey::Digit2 => (3, 1),
        HostKey::Digit3 => (3, 2),
        HostKey::Digit4 => (3, 3),
        HostKey::Digit5 => (3, 4),
        HostKey::Digit0 => (4, 0),
        HostKey::Digit9 => (4, 1),
        HostKey::Digit8 => (4, 2),
        HostKey::Digit7 => (4, 3),
        HostKey::Digit6 => (4, 4),
        HostKey::P => (5, 0),
        HostKey::O => (5, 1),
        HostKey::I => (5, 2),
        HostKey::U => (5, 3),
        HostKey::Y => (5, 4),
        HostKey::Enter => (6, 0),
        HostKey::L => (6, 1),
        HostKey::K => (6, 2),
        HostKey::J => (6, 3),
        HostKey::H => (6, 4),
        HostKey::Space => (7, 0),
        HostKey::Period => (7, 1),
        HostKey::M => (7, 2),
        HostKey::N => (7, 3),
        HostKey::B => (7, 4),
        _ => return None,
    })
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        let Some((row, bit)) = place(key) else {
            return;
        };
        self.keys.set_down(row, bit, true);
    }

    fn key_up(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        let Some((row, bit)) = place(key) else {
            return;
        };
        self.keys.set_down(row, bit, false);
    }

    fn typed_char(&mut self, ch: char) {
        let Some(rows) = super::typing::rows_for(ch) else {
            return;
        };
        self.keys.type_chord(rows);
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
        let mut bridge = Bridge::new(keys.clone());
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
    fn a_typed_z_is_unshifted_and_a_quote_holds_shift_until_both_rows_are_read() {
        let keys = KeyMatrix::new();
        let mut bridge = Bridge::new(keys.clone());
        bridge.typed_char('z');
        assert_eq!(keys.pressed(0xFE), 0x02);
        assert_eq!(keys.pressed(0xFE), 0);
        bridge.typed_char('"');
        assert_eq!(keys.pressed(0xFE), 0x01);
        assert_eq!(keys.pressed(0xDF), 0x10);
        assert_eq!(keys.pressed(0xFE), 0);
        bridge.typed_char('a');
        assert_eq!(keys.pressed(0xFE), 0);
        assert_eq!(keys.pressed(0xFD), 0x01);
        bridge.typed_char('\u{01}');
        assert_eq!(keys.pressed(0xFD), 0);
    }
}
