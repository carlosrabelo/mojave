//! SDL events translated into the keyboard trait.

use mojave_core::{Cpu, Machine};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::Scancode;

/// `true` when the window was closed.
pub(crate) fn take_event<C: Cpu>(machine: Option<&mut Machine<C>>, event: &Event) -> bool {
    match event {
        Event::Quit { .. } => true,
        Event::Window {
            win_event: WindowEvent::Close,
            ..
        } => true,
        Event::KeyDown {
            scancode: Some(code),
            ..
        } => {
            if let Some(machine) = machine {
                machine.key_down(scancode_id(*code));
            }
            false
        }
        Event::KeyUp {
            scancode: Some(code),
            ..
        } => {
            if let Some(machine) = machine {
                machine.key_up(scancode_id(*code));
            }
            false
        }
        Event::TextInput { text, .. } => {
            if let Some(machine) = machine {
                for ch in text.chars() {
                    machine.typed_char(ch);
                }
            }
            false
        }
        _ => false,
    }
}

pub(crate) fn scancode_id(code: Scancode) -> u16 {
    u16::try_from(code as u32).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use mojave_core::{Cpu, Keyboard, Machine, SharedBus};
    use sdl2::event::{Event, WindowEvent};
    use sdl2::keyboard::{Keycode, Mod, Scancode};

    use super::take_event;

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

    #[derive(Debug, PartialEq, Eq)]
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

    fn machine(edges: Rc<RefCell<Vec<Edge>>>) -> Machine<Idle> {
        let mut machine = Machine::new(Idle { bus: None });
        machine.set_keyboard(Log { edges });
        machine
    }

    #[test]
    fn a_key_down_reaches_the_keyboard_and_closing_ends_the_frame() {
        let edges = Rc::new(RefCell::new(Vec::new()));
        let mut machine = machine(Rc::clone(&edges));
        let down = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::A),
            scancode: Some(Scancode::A),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut machine), &down));
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::A),
            scancode: Some(Scancode::A),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut machine), &up));
        let text = Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: "A".to_string(),
        };
        assert!(!take_event(Some(&mut machine), &text));
        assert_eq!(
            edges.borrow().as_slice(),
            &[
                Edge::Down(Scancode::A as u16),
                Edge::Up(Scancode::A as u16),
                Edge::Char('A'),
            ]
        );

        let quit = Event::Quit { timestamp: 0 };
        assert!(take_event(Some(&mut machine), &quit));
        let close = Event::Window {
            timestamp: 0,
            window_id: 0,
            win_event: WindowEvent::Close,
        };
        assert!(take_event::<Idle>(None, &close));
        assert_eq!(edges.borrow().len(), 3);
    }
}
