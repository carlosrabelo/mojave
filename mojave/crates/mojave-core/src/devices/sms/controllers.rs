//! Two Master System pads and pause. Port bits are active low.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::{HostKey, Keyboard};

/// Pad buttons in the order used on port `0xDC` for pad 1.
pub const BTN_UP: u8 = 1 << 0;
pub const BTN_DOWN: u8 = 1 << 1;
pub const BTN_LEFT: u8 = 1 << 2;
pub const BTN_RIGHT: u8 = 1 << 3;
pub const BTN_1: u8 = 1 << 4;
pub const BTN_2: u8 = 1 << 5;

#[derive(Default)]
struct State {
    /// Pressed buttons per pad (`1` = down), bits matching `BTN_*`.
    buttons: [u8; 2],
    pause: bool,
}

/// Shared pads the I/O ports read and the host bridge drives.
#[derive(Clone, Default)]
pub struct Pads {
    state: Rc<RefCell<State>>,
}

impl Pads {
    /// Both pads idle, pause clear.
    pub fn new() -> Self {
        Self::default()
    }

    /// Release every button and pause.
    pub fn clear(&self) {
        *self.state.borrow_mut() = State::default();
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
    }

    /// Hold or release the Pause key (NMI while held).
    pub fn set_pause(&self, down: bool) {
        self.state.borrow_mut().pause = down;
    }

    /// True while Pause is held.
    pub fn pause(&self) -> bool {
        self.state.borrow().pause
    }

    /// Port `0xDC` value (active low).
    pub fn read_dc(&self) -> u8 {
        let state = self.state.borrow();
        let mut value = 0xFFu8;
        let p1 = state.buttons[0];
        let p2 = state.buttons[1];
        for bit in 0..6u8 {
            if p1 & (1 << bit) != 0 {
                value &= !(1 << bit);
            }
        }
        if p2 & BTN_UP != 0 {
            value &= !(1 << 6);
        }
        if p2 & BTN_DOWN != 0 {
            value &= !(1 << 7);
        }
        value
    }

    /// Port `0xDD` value (active low). Unused bits stay high.
    pub fn read_dd(&self) -> u8 {
        let state = self.state.borrow();
        let p2 = state.buttons[1];
        let mut value = 0xFFu8;
        if p2 & BTN_LEFT != 0 {
            value &= !(1 << 0);
        }
        if p2 & BTN_RIGHT != 0 {
            value &= !(1 << 1);
        }
        if p2 & BTN_1 != 0 {
            value &= !(1 << 2);
        }
        if p2 & BTN_2 != 0 {
            value &= !(1 << 3);
        }
        value
    }
}

/// Host keys into pad 1, pad 2, and Pause.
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
            if key == HostKey::Enter {
                self.pads.set_pause(true);
                continue;
            }
            if let Some((pad, mask)) = place(key) {
                self.pads.set_bits(pad, mask, true);
            }
        }
    }
}

fn place(key: HostKey) -> Option<(usize, u8)> {
    Some(match key {
        HostKey::Up => (0, BTN_UP),
        HostKey::Down => (0, BTN_DOWN),
        HostKey::Left => (0, BTN_LEFT),
        HostKey::Right => (0, BTN_RIGHT),
        HostKey::Z => (0, BTN_1),
        HostKey::X => (0, BTN_2),
        HostKey::I => (1, BTN_UP),
        HostKey::K => (1, BTN_DOWN),
        HostKey::J => (1, BTN_LEFT),
        HostKey::L => (1, BTN_RIGHT),
        HostKey::N => (1, BTN_1),
        HostKey::M => (1, BTN_2),
        _ => return None,
    })
}

fn is_bridge_key(key: HostKey) -> bool {
    key == HostKey::Enter || place(key).is_some()
}

impl Keyboard for Bridge {
    fn key_down(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| !is_bridge_key(k)) {
            return;
        }
        self.down.borrow_mut().insert(key);
        self.sync();
    }

    fn key_up(&mut self, key: u16) {
        if HostKey::from_id(key).is_none_or(|k| !is_bridge_key(k)) {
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
    use super::{BTN_1, Bridge, Pads};
    use crate::{HostKey, Keyboard};

    #[test]
    fn pad1_up_clears_bit_0_on_dc() {
        let pads = Pads::new();
        assert_eq!(pads.read_dc(), 0xFF);
        pads.set_bits(0, BTN_1, true);
        assert_eq!(pads.read_dc() & 0x10, 0);
        assert_eq!(pads.read_dc() & !0x10, 0xEF);
    }

    #[test]
    fn a_host_z_is_pad1_button_1() {
        let pads = Pads::new();
        let mut bridge = Bridge::new(pads.clone());
        bridge.key_down(HostKey::Z.id());
        assert_eq!(pads.read_dc() & 0x10, 0);
        bridge.key_up(HostKey::Z.id());
        assert_eq!(pads.read_dc() & 0x10, 0x10);
    }

    #[test]
    fn enter_holds_pause() {
        let pads = Pads::new();
        let mut bridge = Bridge::new(pads.clone());
        bridge.key_down(HostKey::Enter.id());
        assert!(pads.pause());
        bridge.key_up(HostKey::Enter.id());
        assert!(!pads.pause());
    }
}
