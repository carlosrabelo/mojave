//! SDL events translated into the keyboard trait.

use mojave_core::{Cpu, HostKey, Machine};
use sdl2::event::{Event, WindowEvent};
use sdl2::keyboard::{Mod, Scancode};

/// `true` when the window was closed.
pub(crate) fn take_event<C: Cpu>(machine: Option<&mut Machine<C>>, event: &Event) -> bool {
    match event {
        Event::Quit { .. } => true,
        Event::Window {
            win_event: WindowEvent::Close,
            ..
        } => true,
        Event::KeyDown {
            scancode: Some(Scancode::F12),
            repeat: false,
            ..
        } => {
            if let Some(machine) = machine {
                machine.reset();
            }
            false
        }
        Event::KeyDown {
            scancode: Some(Scancode::F12),
            ..
        }
        | Event::KeyUp {
            scancode: Some(Scancode::F12),
            ..
        } => false,
        Event::KeyDown {
            scancode: Some(Scancode::C),
            keymod,
            repeat: false,
            ..
        } if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => {
            if let Some(machine) = machine {
                machine.raise_break();
            }
            false
        }
        Event::KeyUp {
            scancode: Some(Scancode::C),
            ..
        } => {
            if let Some(machine) = machine {
                machine.release_break();
                if let Some(key) = host_key(Scancode::C) {
                    machine.key_up(key.id());
                }
            }
            false
        }
        Event::TextInput { text, .. } => {
            if let Some(machine) = machine {
                for ch in text.chars() {
                    if machine.accepts_text_char(ch) {
                        machine.typed_char(ch);
                    }
                }
            }
            false
        }
        Event::KeyDown {
            scancode: Some(code),
            ..
        } => {
            if let Some(machine) = machine
                && let Some(key) = host_key(*code)
            {
                machine.key_down(key.id());
            }
            false
        }
        Event::KeyUp {
            scancode: Some(code),
            ..
        } => {
            if let Some(machine) = machine
                && let Some(key) = host_key(*code)
            {
                machine.key_up(key.id());
            }
            false
        }
        _ => false,
    }
}

fn host_key(code: Scancode) -> Option<HostKey> {
    Some(match code {
        Scancode::A => HostKey::A,
        Scancode::B => HostKey::B,
        Scancode::C => HostKey::C,
        Scancode::D => HostKey::D,
        Scancode::E => HostKey::E,
        Scancode::F => HostKey::F,
        Scancode::G => HostKey::G,
        Scancode::H => HostKey::H,
        Scancode::I => HostKey::I,
        Scancode::J => HostKey::J,
        Scancode::K => HostKey::K,
        Scancode::L => HostKey::L,
        Scancode::M => HostKey::M,
        Scancode::N => HostKey::N,
        Scancode::O => HostKey::O,
        Scancode::P => HostKey::P,
        Scancode::Q => HostKey::Q,
        Scancode::R => HostKey::R,
        Scancode::S => HostKey::S,
        Scancode::T => HostKey::T,
        Scancode::U => HostKey::U,
        Scancode::V => HostKey::V,
        Scancode::W => HostKey::W,
        Scancode::X => HostKey::X,
        Scancode::Y => HostKey::Y,
        Scancode::Z => HostKey::Z,
        Scancode::Num0 => HostKey::Digit0,
        Scancode::Num1 => HostKey::Digit1,
        Scancode::Num2 => HostKey::Digit2,
        Scancode::Num3 => HostKey::Digit3,
        Scancode::Num4 => HostKey::Digit4,
        Scancode::Num5 => HostKey::Digit5,
        Scancode::Num6 => HostKey::Digit6,
        Scancode::Num7 => HostKey::Digit7,
        Scancode::Num8 => HostKey::Digit8,
        Scancode::Num9 => HostKey::Digit9,
        Scancode::Semicolon => HostKey::Semicolon,
        Scancode::Comma => HostKey::Comma,
        Scancode::Minus => HostKey::Minus,
        Scancode::Period => HostKey::Period,
        Scancode::Slash => HostKey::Slash,
        Scancode::Grave => HostKey::At,
        Scancode::Apostrophe => HostKey::Quote,
        Scancode::Equals => HostKey::Equals,
        Scancode::KpPlus => HostKey::Plus,
        Scancode::KpMultiply => HostKey::Asterisk,
        Scancode::Return | Scancode::KpEnter => HostKey::Enter,
        Scancode::LShift => HostKey::Shift,
        Scancode::RShift => HostKey::RightShift,
        Scancode::LCtrl | Scancode::RCtrl => HostKey::Control,
        Scancode::CapsLock => HostKey::CapsLock,
        Scancode::F1 => HostKey::F1,
        Scancode::F2 => HostKey::F2,
        Scancode::F3 => HostKey::F3,
        Scancode::Up => HostKey::Up,
        Scancode::Down => HostKey::Down,
        Scancode::Left => HostKey::Left,
        Scancode::Right => HostKey::Right,
        Scancode::Space => HostKey::Space,
        Scancode::Escape | Scancode::Pause => HostKey::Escape,
        Scancode::Backspace => HostKey::Backspace,
        Scancode::Delete | Scancode::Home => HostKey::Clear,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use mojave_core::{Cpu, HostKey, Keyboard, Machine, SharedBus};
    use mojave_session::Registry;
    use sdl2::event::{Event, WindowEvent};
    use sdl2::keyboard::{Keycode, Mod, Scancode};

    use super::take_event;

    struct Idle {
        bus: Option<SharedBus>,
        resets: Rc<Cell<u32>>,
    }

    impl Cpu for Idle {
        fn reset(&mut self) {
            self.resets.set(self.resets.get() + 1);
        }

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

        fn accepts_text_char(&self, ch: char) -> bool {
            matches!(ch, '"' | ',')
        }
    }

    fn machine(edges: Rc<RefCell<Vec<Edge>>>, resets: Rc<Cell<u32>>) -> Machine<Idle> {
        let mut machine = Machine::new(Idle { bus: None, resets });
        machine.set_keyboard(Log { edges });
        machine
    }

    fn key(code: Scancode, repeat: bool) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::F12),
            scancode: Some(code),
            keymod: Mod::empty(),
            repeat,
        }
    }

    #[test]
    fn a_key_down_reaches_the_keyboard_and_closing_ends_the_frame() {
        let edges = Rc::new(RefCell::new(Vec::new()));
        let mut machine = machine(Rc::clone(&edges), Rc::new(Cell::new(0)));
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
        let letter = Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: "A".to_string(),
        };
        assert!(!take_event(Some(&mut machine), &letter));
        let quote = Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: "\"".to_string(),
        };
        assert!(!take_event(Some(&mut machine), &quote));
        let comma = Event::TextInput {
            timestamp: 0,
            window_id: 0,
            text: ",".to_string(),
        };
        assert!(!take_event(Some(&mut machine), &comma));
        assert_eq!(
            edges.borrow().as_slice(),
            &[
                Edge::Down(HostKey::A.id()),
                Edge::Up(HostKey::A.id()),
                Edge::Char('"'),
                Edge::Char(','),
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
        assert_eq!(edges.borrow().len(), 4);
    }

    #[test]
    fn f12_resets_the_machine_and_does_not_reach_the_keyboard() {
        let edges = Rc::new(RefCell::new(Vec::new()));
        let resets = Rc::new(Cell::new(0));
        let mut machine = machine(Rc::clone(&edges), Rc::clone(&resets));
        assert!(!take_event(Some(&mut machine), &key(Scancode::F12, false)));
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::F12),
            scancode: Some(Scancode::F12),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut machine), &up));
        assert!(!take_event(Some(&mut machine), &key(Scancode::F12, true)));
        assert!(edges.borrow().is_empty());
        assert_eq!(resets.get(), 1);

        let mut model_i = Registry::builtin()
            .lookup("trs80m1l1")
            .expect("preset")
            .machine();
        model_i.bus().borrow_mut().write_port(0x00FF, 0x08);
        assert!(!take_event(Some(&mut model_i), &key(Scancode::F12, false)));
        assert_eq!(model_i.bus().borrow_mut().read_port(0x00FF), 0xC0);
        for address in [
            0x3801, 0x3802, 0x3804, 0x3808, 0x3810, 0x3820, 0x3840, 0x3880,
        ] {
            assert_eq!(model_i.bus().borrow_mut().read(address), 0);
        }
        assert!(!take_event(Some(&mut model_i), &key(Scancode::A, false)));
        assert_eq!(model_i.bus().borrow_mut().read(0x3801), 0x02);
        let release = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::A),
            scancode: Some(Scancode::A),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut model_i), &release));
        assert_eq!(model_i.bus().borrow_mut().read(0x3801), 0);
        assert!(!take_event(
            Some(&mut model_i),
            &key(Scancode::Escape, false)
        ));
        assert_eq!(model_i.bus().borrow_mut().read(0x3840), 0x04);
        assert!(!take_event(
            Some(&mut model_i),
            &key(Scancode::Backspace, false)
        ));
        assert_eq!(model_i.bus().borrow_mut().read(0x3840), 0x24);
        assert!(!take_event(
            Some(&mut model_i),
            &key(Scancode::Delete, false)
        ));
        assert_eq!(model_i.bus().borrow_mut().read(0x3840), 0x26);
        assert!(!take_event(
            Some(&mut model_i),
            &key(Scancode::Return, false)
        ));
        assert_eq!(model_i.bus().borrow_mut().read(0x3840), 0x27);
        assert!(!take_event(
            Some(&mut model_i),
            &key(Scancode::LCtrl, false)
        ));
        assert_eq!(model_i.bus().borrow_mut().read(0x3840), 0x27);
        assert_eq!(model_i.bus().borrow_mut().read(0x3880), 0);

        let mut model_iii = Registry::builtin()
            .lookup("trs80m3")
            .expect("preset")
            .machine();
        assert!(!take_event(
            Some(&mut model_iii),
            &key(Scancode::RShift, false)
        ));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3880), 0x02);
        assert!(!take_event(
            Some(&mut model_iii),
            &key(Scancode::LCtrl, false)
        ));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3880), 0x06);
        assert!(!take_event(
            Some(&mut model_iii),
            &key(Scancode::CapsLock, false)
        ));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3880), 0x0E);
        assert!(!take_event(Some(&mut model_iii), &key(Scancode::F1, false)));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3880), 0x1E);
    }

    #[test]
    fn ctrl_c_raises_tty_break_and_does_not_close_the_window() {
        use mojave_core::Tty;

        let edges = Rc::new(RefCell::new(Vec::new()));
        let tty = Tty::new();
        let mut machine = machine(Rc::clone(&edges), Rc::new(Cell::new(0)));
        machine
            .attach_device(0x1000, 0x1002, tty.clone())
            .expect("tty");
        machine.set_tty(tty);
        let ctrl_c = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::C),
            scancode: Some(Scancode::C),
            keymod: Mod::LCTRLMOD,
            repeat: false,
        };
        assert!(!take_event(Some(&mut machine), &ctrl_c));
        assert!(edges.borrow().is_empty());
        assert_eq!(machine.bus().borrow_mut().read(0x1001), 0x06);
        bus_write_status_clears_break(&mut machine);
    }

    #[test]
    fn ctrl_c_holds_break_until_c_is_released() {
        let mut model_iii = Registry::builtin()
            .lookup("trs80m3")
            .expect("preset")
            .machine();
        let ctrl_c = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::C),
            scancode: Some(Scancode::C),
            keymod: Mod::LCTRLMOD,
            repeat: false,
        };
        assert!(!take_event(Some(&mut model_iii), &ctrl_c));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3840), 0x04);
        assert_eq!(model_iii.bus().borrow_mut().read(0x3840), 0x04);
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::C),
            scancode: Some(Scancode::C),
            keymod: Mod::LCTRLMOD,
            repeat: false,
        };
        assert!(!take_event(Some(&mut model_iii), &up));
        assert_eq!(model_iii.bus().borrow_mut().read(0x3840), 0);
    }

    #[test]
    fn a_zx80_z_clears_bit_1_on_port_fe() {
        let mut built = Registry::builtin()
            .lookup("zx80")
            .expect("preset")
            .machine();
        let down = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &down));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFD);
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &up));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_zx81_z_clears_bit_1_on_port_fe() {
        let mut built = Registry::builtin()
            .lookup("zx81")
            .expect("preset")
            .machine();
        let down = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &down));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFD);
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &up));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
    }

    #[test]
    fn a_zxspectrum_z_clears_bit_1_on_port_fe() {
        let mut built = Registry::builtin()
            .lookup("zxspectrum")
            .expect("preset")
            .machine();
        let down = Event::KeyDown {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &down));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFD);
        let up = Event::KeyUp {
            timestamp: 0,
            window_id: 0,
            keycode: Some(Keycode::Z),
            scancode: Some(Scancode::Z),
            keymod: Mod::empty(),
            repeat: false,
        };
        assert!(!take_event(Some(&mut built), &up));
        assert_eq!(built.bus().borrow_mut().read_port(0xFEFE), 0xFF);
    }

    fn bus_write_status_clears_break(machine: &mut Machine<Idle>) {
        machine.bus().borrow_mut().write(0x1001, 0);
        assert_eq!(machine.bus().borrow_mut().read(0x1001), 0x02);
    }
}
