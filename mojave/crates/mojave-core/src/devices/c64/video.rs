//! VIC-II drawer that syncs the bank from the C64 map before painting.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Framebuffer, SharedBus, Video};

use super::map::MapState;

/// Paints through the shared map state so the bank matches RAM and CIA 2.
#[derive(Clone)]
pub struct VicVideo {
    state: Rc<RefCell<MapState>>,
}

impl VicVideo {
    /// Draw using `state` (the same handle the map device owns).
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl Video for VicVideo {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        let mut state = self.state.borrow_mut();
        state.sync_vic_bank();
        state.vic_mut().refresh(bus, screen);
    }
}
