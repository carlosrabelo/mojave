//! Model I keyboard matrix. Eight rows. No CONTROL key and no CAPS LOCK.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use crate::{Device, HostKey, Keyboard};

/// Bits that exist on each row. Row 3 is X Y Z. Row 7 is SHIFT.
const LIVE: [u8; 8] = [0xFF, 0xFF, 0xFF, 0x07, 0xFF, 0xFF, 0xFF, 0x01];

struct Chord {
    rows: [u8; 8],
    unseen: u8,
}

struct Rows {
    /// Keys the host is holding.
    held: [u8; 8],
    /// A tap the guest has not scanned on its own row yet.
    pending: [u8; 8],
    /// Bits a single-row read has already shown.
    seen: [u8; 8],
    /// Host keys that are down. A repeat does not start a new press.
    host_down: [bool; 64],
    /// The guest saw a key and is waiting for the matrix to read clear.
    awaiting_release: bool,
    typed: VecDeque<Chord>,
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
            rows: Rc::new(RefCell::new(Rows {
                held: [0; 8],
                pending: [0; 8],
                seen: [0; 8],
                host_down: [false; 64],
                awaiting_release: false,
                typed: VecDeque::new(),
            })),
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
        let index = usize::from(row);
        if down {
            rows.held[index] |= mask;
        } else {
            rows.held[index] &= !mask;
            rows.pending[index] &= !mask;
        }
    }

    fn press_host(&mut self, key: HostKey) {
        let id = usize::from(key.id());
        if id >= 64 {
            return;
        }
        let mut rows = self.rows.borrow_mut();
        if rows.host_down[id] {
            return;
        }
        rows.host_down[id] = true;
        let Some((row, bit)) = place(key) else {
            return;
        };
        let index = usize::from(row);
        let mask = LIVE[index] & (1 << bit);
        rows.held[index] |= mask;
        rows.pending[index] &= !mask;
        rows.seen[index] &= !mask;
    }

    fn release_host(&mut self, key: HostKey) {
        let id = usize::from(key.id());
        if id >= 64 {
            return;
        }
        let mut rows = self.rows.borrow_mut();
        if !rows.host_down[id] {
            return;
        }
        rows.host_down[id] = false;
        let Some((row, bit)) = place(key) else {
            return;
        };
        let index = usize::from(row);
        let mask = LIVE[index] & (1 << bit);
        rows.held[index] &= !mask;
        if (rows.seen[index] & mask) == 0 {
            rows.pending[index] |= mask;
        }
    }
}

fn place(key: HostKey) -> Option<(u8, u8)> {
    Some(match key {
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
        HostKey::Clear => (6, 1),
        HostKey::Escape => (6, 2),
        HostKey::Up => (6, 3),
        HostKey::Down => (6, 4),
        HostKey::Left | HostKey::Backspace => (6, 5),
        HostKey::Right => (6, 6),
        HostKey::Space => (6, 7),
        HostKey::Shift | HostKey::RightShift => (7, 0),
        HostKey::Control | HostKey::CapsLock | HostKey::F1 | HostKey::F2 | HostKey::F3 => {
            return None;
        }
    })
}

impl Keyboard for KeyMatrix {
    fn key_down(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        self.press_host(key);
    }

    fn key_up(&mut self, key: u16) {
        let Some(key) = HostKey::from_id(key) else {
            return;
        };
        self.release_host(key);
    }

    fn typed_char(&mut self, ch: char) {
        let Some(chord) = chord(ch) else {
            return;
        };
        self.rows.borrow_mut().typed.push_back(chord);
    }
}

/// Model I legend. `@` is the `@` key. `"` is SHIFT and `2`. A lowercase letter leaves SHIFT up.
fn chord(ch: char) -> Option<Chord> {
    let (key, shift) = legend(ch)?;
    let (row, bit) = place(key)?;
    let mut rows = [0u8; 8];
    rows[usize::from(row)] |= 1u8 << bit;
    if shift {
        rows[7] |= 0x01;
    }
    let mut unseen = 0;
    for (index, bits) in rows.iter().enumerate() {
        if *bits != 0 {
            unseen |= 1u8 << index;
        }
    }
    Some(Chord { rows, unseen })
}

fn legend(ch: char) -> Option<(HostKey, bool)> {
    if ch.is_ascii_alphabetic() {
        return Some((letter(ch.to_ascii_uppercase()), false));
    }
    if ch.is_ascii_digit() {
        return Some((digit(ch), false));
    }
    Some(match ch {
        '@' => (HostKey::At, false),
        '`' => (HostKey::At, true),
        ':' => (HostKey::Colon, false),
        ';' => (HostKey::Semicolon, false),
        ',' => (HostKey::Comma, false),
        '-' => (HostKey::Minus, false),
        '.' => (HostKey::Period, false),
        '/' => (HostKey::Slash, false),
        '*' => (HostKey::Colon, true),
        '+' => (HostKey::Semicolon, true),
        '<' => (HostKey::Comma, true),
        '=' => (HostKey::Minus, true),
        '>' => (HostKey::Period, true),
        '?' => (HostKey::Slash, true),
        '!' => (HostKey::Digit1, true),
        '"' => (HostKey::Digit2, true),
        '#' => (HostKey::Digit3, true),
        '$' => (HostKey::Digit4, true),
        '%' => (HostKey::Digit5, true),
        '&' => (HostKey::Digit6, true),
        '\'' => (HostKey::Digit7, true),
        '(' => (HostKey::Digit8, true),
        ')' => (HostKey::Digit9, true),
        ' ' => (HostKey::Space, false),
        '\r' | '\n' => (HostKey::Enter, false),
        _ => return None,
    })
}

fn letter(ch: char) -> HostKey {
    match ch {
        'A' => HostKey::A,
        'B' => HostKey::B,
        'C' => HostKey::C,
        'D' => HostKey::D,
        'E' => HostKey::E,
        'F' => HostKey::F,
        'G' => HostKey::G,
        'H' => HostKey::H,
        'I' => HostKey::I,
        'J' => HostKey::J,
        'K' => HostKey::K,
        'L' => HostKey::L,
        'M' => HostKey::M,
        'N' => HostKey::N,
        'O' => HostKey::O,
        'P' => HostKey::P,
        'Q' => HostKey::Q,
        'R' => HostKey::R,
        'S' => HostKey::S,
        'T' => HostKey::T,
        'U' => HostKey::U,
        'V' => HostKey::V,
        'W' => HostKey::W,
        'X' => HostKey::X,
        'Y' => HostKey::Y,
        _ => HostKey::Z,
    }
}

fn digit(ch: char) -> HostKey {
    match ch {
        '0' => HostKey::Digit0,
        '1' => HostKey::Digit1,
        '2' => HostKey::Digit2,
        '3' => HostKey::Digit3,
        '4' => HostKey::Digit4,
        '5' => HostKey::Digit5,
        '6' => HostKey::Digit6,
        '7' => HostKey::Digit7,
        '8' => HostKey::Digit8,
        _ => HostKey::Digit9,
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
        let mut rows = self.rows.borrow_mut();
        let typed = rows.typed.front().map(|chord| chord.rows);
        let mut value = 0;
        for row in 0..8 {
            if (select & (1 << row)) != 0 {
                value |= rows.held[row] | rows.pending[row];
                if let Some(typed) = typed {
                    value |= typed[row];
                }
            }
        }
        // A tap stays visible on all-rows probes until a single-row scan.
        // After that scan the guest waits until every row reads clear; a
        // newer tap stays stored and does not hold that wait open.
        if select.count_ones() > 1 && rows.awaiting_release {
            value = 0;
            for row in 0..8 {
                if (select & (1 << row)) != 0 {
                    value |= rows.held[row];
                    if let Some(typed) = typed {
                        value |= typed[row];
                    }
                }
            }
            if value == 0 {
                rows.awaiting_release = false;
            }
        }
        if select.is_power_of_two() {
            let row = select.trailing_zeros() as usize;
            let shown = rows.held[row] | rows.pending[row];
            rows.seen[row] |= shown;
            rows.pending[row] = 0;
            if shown != 0 {
                rows.awaiting_release = true;
            }
            let scanned = rows.typed.front_mut().is_some_and(|chord| {
                chord.unseen &= !select;
                chord.unseen == 0
            });
            if scanned {
                rows.typed.pop_front();
            }
        }
        value
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        let mut rows = self.rows.borrow_mut();
        rows.held = [0; 8];
        rows.pending = [0; 8];
        rows.seen = [0; 8];
        rows.host_down = [false; 64];
        rows.awaiting_release = false;
        rows.typed.clear();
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
    fn a_key_sets_bit_1_and_escape_is_break() {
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
        assert_eq!(bus.read(0x3840), 0x26);
        keys.key_up(HostKey::Escape.id());
        keys.key_up(HostKey::Backspace.id());
        keys.key_up(HostKey::Clear.id());
        assert_eq!(bus.read(0x3840), 0);
        keys.key_down(0xFFFF);
        assert_eq!(bus.read(0x3801), 0);
        keys.key_down(HostKey::Control.id());
        keys.key_down(HostKey::CapsLock.id());
        assert_eq!(bus.read(0x3880), 0);
    }

    #[test]
    fn a_typed_at_is_unshifted_and_a_quote_holds_shift_until_both_rows_are_read() {
        use crate::Keyboard;

        let mut keys = KeyMatrix::new();
        let mut bus = Bus::new();
        bus.attach_memory(0x3800, 0x3C00, keys.clone()).unwrap();
        keys.typed_char('@');
        assert_eq!(bus.read(0x3880), 0);
        assert_eq!(bus.read(0x3801), 0x01);
        assert_eq!(bus.read(0x3801), 0);

        keys.typed_char('"');
        assert_eq!(bus.read(0x3810), 0x04);
        assert_eq!(bus.read(0x3810), 0x04);
        assert_eq!(bus.read(0x3880), 0x01);
        assert_eq!(bus.read(0x3810), 0);
        assert_eq!(bus.read(0x3880), 0);

        keys.typed_char('a');
        keys.typed_char('B');
        assert_eq!(bus.read(0x3801), 0x02);
        assert_eq!(bus.read(0x3880), 0);
        assert_eq!(bus.read(0x3801), 0x04);
        assert_eq!(bus.read(0x3801), 0);
        keys.typed_char('c');
        assert_eq!(bus.read(0x3880), 0);
        assert_eq!(bus.read(0x3801), 0x08);
        assert_eq!(bus.read(0x3801), 0);

        keys.key_down(crate::HostKey::A.id());
        keys.typed_char('!');
        assert_eq!(bus.read(0x3801), 0x02);
        assert_eq!(bus.read(0x3810), 0x02);
        assert_eq!(bus.read(0x3880), 0x01);
        assert_eq!(bus.read(0x3810), 0);
        assert_eq!(bus.read(0x3801), 0x02);
        keys.key_up(crate::HostKey::A.id());

        keys.typed_char('[');
        keys.typed_char('\n');
        assert_eq!(bus.read(0x3840), 0x01);
        Device::reset(&mut keys);
        assert_eq!(bus.read(0x3840), 0);
    }

    #[test]
    fn a_tap_survives_the_all_rows_probe_and_a_repeat_does_not_stick() {
        use crate::{HostKey, Keyboard};

        let mut keys = KeyMatrix::new();
        let mut bus = Bus::new();
        bus.attach_memory(0x3800, 0x3C00, keys.clone()).unwrap();
        keys.key_down(HostKey::C.id());
        keys.key_up(HostKey::C.id());
        assert_eq!(bus.read(0x387F), 0x08);
        assert_eq!(bus.read(0x387F), 0x08);
        assert_eq!(bus.read(0x3801), 0x08);
        assert_eq!(bus.read(0x387F), 0);

        keys.key_down(HostKey::Enter.id());
        assert_eq!(bus.read(0x387F), 0x01);
        keys.key_down(HostKey::Enter.id());
        assert_eq!(bus.read(0x3840), 0x01);
        keys.key_up(HostKey::Enter.id());
        assert_eq!(bus.read(0x3840), 0);

        keys.key_down(HostKey::C.id());
        assert_eq!(bus.read(0x387F), 0x08);
        assert_eq!(bus.read(0x3801), 0x08);
        keys.key_up(HostKey::C.id());
        keys.key_down(HostKey::Digit0.id());
        keys.key_up(HostKey::Digit0.id());
        assert_eq!(bus.read(0x387F), 0);
        assert_eq!(bus.read(0x387F), 0x01);
        assert_eq!(bus.read(0x3810), 0x01);
        assert_eq!(bus.read(0x387F), 0);

        keys.typed_char('c');
        assert_eq!(bus.read(0x387F), 0x08);
        assert_eq!(bus.read(0x3801), 0x08);
        assert_eq!(bus.read(0x3801), 0);
    }
}
