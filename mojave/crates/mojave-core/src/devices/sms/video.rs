//! Paints through the shared map so the VDP the CPU ticks is the one that draws.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Framebuffer, SharedBus, Video};

use super::map::MapState;

/// Draws the VDP frame from the map the CPU already ticks.
#[derive(Clone)]
pub struct SmsVideo {
    state: Rc<RefCell<MapState>>,
}

impl SmsVideo {
    /// Draw using `state` (the same handle the map device owns).
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl Video for SmsVideo {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        Video::refresh(self.state.borrow_mut().vdp_mut(), bus, screen);
    }
}
