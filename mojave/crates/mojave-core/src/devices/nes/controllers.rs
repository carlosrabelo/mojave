//! Two NES pads: strobe on `$4016`, shift on `$4016` / `$4017` reads.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::{HostKey, Keyboard};

/// Button bits in shift order: A, B, Select, Start, Up, Down, Left, Right.
pub const BTN_A: u8 = 1 << 0;
pub const BTN_B: u8 = 1 << 1;
pub const BTN_SELECT: u8 = 1 << 2;
pub const BTN_START: u8 = 1 << 3;
pub const BTN_UP: u8 = 1 << 4;
pub const BTN_DOWN: u8 = 1 << 5;
pub const BTN_LEFT: u8 = 1 << 6;
pub const BTN_RIGHT: u8 = 1 << 7;

#[derive(Default)]
struct State {
    /// Pressed buttons per pad (`1` = down).
    buttons: [u8; 2],
    shift: [u8; 2],
    strobe: bool,
}

/// Shared pads the CPU map reads and the host bridge drives.
#[derive(Clone, Default)]
pub struct Pads {
    state: Rc<RefCell<State>>,
}

impl Pads {
    /// Both pads idle, strobe clear.
    pub fn new() -> Self {
        Self::default()
    }

    /// Release every button on both pads.
    pub fn clear(&self) {
        let mut state = self.state.borrow_mut();
        state.buttons = [0, 0];
        if state.strobe {
            state.shift = [0, 0];
        }
    }

    /// Hold or release `mask` bits on `pad` (`0` or `1`).
    pub fn set_bits(&self, pad: usize, mask: u8, down: bool) {
        if pad > 1 || mask == 0 {
            return;
        }
        let mut state = self.state.borrow_mut();
        if down {
            state.buttons[pad] |= mask;
        } else {
            state.buttons[pad] &= !mask;
        }
        if state.strobe {
            state.shift = state.buttons;
        }
    }

    /// Write bit 0 of `$4016`: set latches both pads; clear starts the shift.
    pub fn write_strobe(&self, value: u8) {
        let mut state = self.state.borrow_mut();
        let on = value & 1 != 0;
        state.strobe = on;
        if on {
            state.shift = state.buttons;
        }
    }

    /// Next shift bit for `pad` in bit 0; other bits 0. After eight reads, returns 1.
    pub fn read(&self, pad: usize) -> u8 {
        if pad > 1 {
            return 0;
        }
        let mut state = self.state.borrow_mut();
        if state.strobe {
            state.shift = state.buttons;
        }
        let bit = state.shift[pad] & 1;
        if !state.strobe {
            // Fill 1s from the left so reads past the eighth button return 1.
            state.shift[pad] = (state.shift[pad] >> 1) | 0x80;
        }
        bit
    }
}

/// Host keys into pad 1 and pad 2 buttons.
#[derive(Clone)]
pub struct Bridge {
    pads: Pads,
    down: RefCell<BTreeSet<u16>>,
}

impl Bridge {
    /// Drive `pads` from SDL/Qt key edges.
    pub fn new(pads: Pads) -> Self {
        Self {
            pads,
            down: RefCell::new(BTreeSet::new()),
        }
    }

    fn sync(&self) {
        self.pads.clear();
        for id in self.down.borrow().iter().copied() {
            let Some(key) = HostKey::from_id(id) else {
                continue;
            };
            if let Some((pad, mask)) = place(key) {
                self.pads.set_bits(pad, mask, true);
            }
        }
    }
}

fn place(key: HostKey) -> Option<(usize, u8)> {
    Some(match key {
        // Pad 1
        HostKey::Z => (0, BTN_A),
        HostKey::X => (0, BTN_B),
        HostKey::RightShift => (0, BTN_SELECT),
        HostKey::Enter => (0, BTN_START),
        HostKey::Up => (0, BTN_UP),
        HostKey::Down => (0, BTN_DOWN),
        HostKey::Left => (0, BTN_LEFT),
        HostKey::Right => (0, BTN_RIGHT),
        // Pad 2
        HostKey::N => (1, BTN_A),
        HostKey::M => (1, BTN_B),
        HostKey::Comma => (1, BTN_SELECT),
        HostKey::Period => (1, BTN_START),
        HostKey::I => (1, BTN_UP),
        HostKey::K => (1, BTN_DOWN),
        HostKey::J => (1, BTN_LEFT),
        HostKey::L => (1, BTN_RIGHT),
        _ => return None,
    })
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| place(k).is_none()) {
            return;
        }
        self.down.borrow_mut().insert(key);
        self.sync();
    }

    fn key_up(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| place(k).is_none()) {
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
    use super::{BTN_A, BTN_B, Bridge, Pads};
    use crate::{HostKey, Keyboard};

    #[test]
    fn strobe_latches_and_shift_returns_a_then_b() {
        let pads = Pads::new();
        pads.set_bits(0, BTN_A | BTN_B, true);
        pads.write_strobe(1);
        assert_eq!(pads.read(0), 1); // A while strobing
        pads.write_strobe(0);
        assert_eq!(pads.read(0), 1); // A
        assert_eq!(pads.read(0), 1); // B
        assert_eq!(pads.read(0), 0); // Select up
        for _ in 0..5 {
            let _ = pads.read(0);
        }
        assert_eq!(pads.read(0), 1); // past eight bits
    }

    #[test]
    fn a_host_z_is_pad1_a() {
        let pads = Pads::new();
        let mut bridge = Bridge::new(pads.clone());
        bridge.key_down(HostKey::Z.id());
        pads.write_strobe(1);
        pads.write_strobe(0);
        assert_eq!(pads.read(0), 1);
        bridge.key_up(HostKey::Z.id());
        pads.write_strobe(1);
        pads.write_strobe(0);
        assert_eq!(pads.read(0), 0);
    }
}
