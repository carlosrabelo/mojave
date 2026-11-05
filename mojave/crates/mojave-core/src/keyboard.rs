//! Host keyboard edges. A frontend translates its events into this trait.
//!
//! A key is a [`HostKey`]. A typed character is separate.

macro_rules! host_keys {
    ($($name:ident),* $(,)?) => {
        /// A host key both frontends can name. The id is the wire value of [`Keyboard::key_down`].
        #[repr(u16)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum HostKey {
            $($name,)*
        }

        impl HostKey {
            /// The `u16` passed to the keyboard trait.
            pub fn id(self) -> u16 {
                self as u16
            }

            /// The key named by `id`, when it is one of these keys.
            pub fn from_id(id: u16) -> Option<Self> {
                $(
                    if id == Self::$name as u16 {
                        return Some(Self::$name);
                    }
                )*
                None
            }
        }
    };
}

host_keys! {
    A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    At, Colon, Semicolon, Comma, Minus, Period, Slash,
    Enter, Shift, Up, Down, Left, Right, Space,
    Escape, Backspace, Clear,
    Control, CapsLock, F1, F2, F3, RightShift,
    Quote, Equals, Plus, Asterisk,
}

/// Key down, key up, and one typed character.
pub trait Keyboard {
    /// The host key `key` went down.
    fn key_down(&mut self, key: u16);

    /// The host key `key` went up.
    fn key_up(&mut self, key: u16);

    /// The host produced the character `ch`.
    fn typed_char(&mut self, ch: char);

    /// Whether a host text event should call [`Self::typed_char`] for `ch`.
    ///
    /// Defaults to false. A text event then does not press a key. A keyboard
    /// that wants the character opts in.
    fn accepts_text_char(&self, ch: char) -> bool {
        let _ = ch;
        false
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::{Cpu, Keyboard, Machine, SharedBus};

    struct Idle {
        bus: Option<SharedBus>,
    }

    impl Cpu for Idle {
        fn step(&mut self) -> u32 {
            1
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    enum Edge {
        Down(u16),
        Up(u16),
        Char(char),
    }

    struct Log {
        edges: Rc<RefCell<Vec<Edge>>>,
    }

    impl Keyboard for Log {
        fn key_down(&mut self, key: u16) {
            self.edges.borrow_mut().push(Edge::Down(key));
        }

        fn key_up(&mut self, key: u16) {
            self.edges.borrow_mut().push(Edge::Up(key));
        }

        fn typed_char(&mut self, ch: char) {
            self.edges.borrow_mut().push(Edge::Char(ch));
        }
    }

    #[test]
    fn a_machine_without_a_keyboard_ignores_host_keys() {
        let mut machine = Machine::new(Idle { bus: None });
        machine.key_down(0x1C);
        machine.key_up(0x1C);
        machine.typed_char('a');
    }

    #[test]
    fn key_down_key_up_and_a_typed_character_reach_the_keyboard() {
        let edges = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(Idle { bus: None });
        machine.set_keyboard(Log {
            edges: Rc::clone(&edges),
        });
        machine.key_down(0x1C);
        machine.typed_char('A');
        machine.key_up(0x1C);
        assert_eq!(
            edges.borrow().as_slice(),
            &[Edge::Down(0x1C), Edge::Char('A'), Edge::Up(0x1C)]
        );
    }
}
