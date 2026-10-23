//! Screen registry. An id names one shared framebuffer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::Framebuffer;

/// Framebuffer shared by every machine that requested the same id.
pub type SharedFramebuffer = Rc<RefCell<Framebuffer>>;

/// Draws guest VRAM into a framebuffer. `refresh` is the whole redraw.
pub trait Video {
    /// Redraw from `bus` into `screen`.
    fn refresh(&mut self, bus: &crate::SharedBus, screen: &mut Framebuffer);
}

/// Maps a screen id to one framebuffer. The first request chooses the size.
#[derive(Debug, Default)]
pub struct ScreenRegistry {
    screens: HashMap<String, SharedFramebuffer>,
}

impl ScreenRegistry {
    /// Empty registry.
    pub fn new() -> Self {
        Self {
            screens: HashMap::new(),
        }
    }

    /// The framebuffer for `id`, created at `width` by `height` the first time.
    pub fn request(&mut self, id: &str, width: u16, height: u16) -> SharedFramebuffer {
        if let Some(screen) = self.screens.get(id) {
            return Rc::clone(screen);
        }
        let screen = Rc::new(RefCell::new(Framebuffer::new(width, height)));
        self.screens.insert(id.to_string(), Rc::clone(&screen));
        screen
    }

    /// The framebuffer already stored for `id`.
    pub fn get(&self, id: &str) -> Option<SharedFramebuffer> {
        self.screens.get(id).map(Rc::clone)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crate::{Cpu, Machine, ScreenRegistry, SharedBus};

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

    fn machine() -> Machine<Idle> {
        Machine::new(Idle { bus: None })
    }

    #[test]
    fn a_headless_machine_has_no_screen_and_main_uses_the_requested_size() {
        let mut registry = ScreenRegistry::new();
        let mut headless = machine();
        assert!(headless.screen().is_none());
        assert!(
            headless
                .request_screen(&mut registry, None, 320, 200)
                .is_none()
        );
        assert!(registry.get("main").is_none());

        let mut first = machine();
        let screen = first
            .request_screen(&mut registry, Some("main"), 320, 200)
            .unwrap();
        assert_eq!(screen.borrow().width(), 320);
        assert_eq!(screen.borrow().height(), 200);
        screen.borrow_mut().set_pixel(1, 2, 0xFF00_11AA);

        let mut second = machine();
        let shared = second
            .request_screen(&mut registry, Some("main"), 100, 80)
            .unwrap();
        assert_eq!(shared.borrow().width(), 320);
        assert_eq!(shared.borrow().height(), 200);
        assert_eq!(shared.borrow().get_pixel(1, 2), 0xFF00_11AA);
        assert!(Rc::ptr_eq(&screen, &shared));
    }
}
