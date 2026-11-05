//! Paints through the shared NES map so CHR and CIRAM match the cartridge.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Framebuffer, SharedBus, Video};

use super::map::MapState;

/// Draws the PPU frame from the map the CPU already ticks.
#[derive(Clone)]
pub struct NesVideo {
    state: Rc<RefCell<MapState>>,
}

impl NesVideo {
    /// Draw using `state` (the same handle the map device owns).
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl Video for NesVideo {
    fn refresh(&mut self, bus: &SharedBus, screen: &mut Framebuffer) {
        Video::refresh(self.state.borrow_mut().ppu_mut(), bus, screen);
    }
}
