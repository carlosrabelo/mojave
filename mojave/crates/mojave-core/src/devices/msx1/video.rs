//! Paints through the shared map so the VDP the CPU sees is the one that draws.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Framebuffer, SharedBus, Video};

use super::map::MapState;

/// Draws the TMS9918A frame from the map the CPU already owns.
#[derive(Clone)]
pub struct MsxVideo {
    state: Rc<RefCell<MapState>>,
}

impl MsxVideo {
    /// Draw using `state` (the same handle the map device owns).
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl Video for MsxVideo {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        let mut state = self.state.borrow_mut();
        state.vdp_mut().on_frame();
        Video::refresh(state.vdp_mut(), bus, screen);
    }
}
