//! PPI port window over the shared map state.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, PortDevice};

use super::map::MapState;

/// Low-byte decode for `0xA8`–`0xAB`.
#[derive(Clone)]
pub struct PpiPort {
    state: Rc<RefCell<MapState>>,
}

impl PpiPort {
    /// Forward port traffic to the PPI inside `state`.
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl PortDevice for PpiPort {
    fn read_port(&mut self, address: u16) -> u8 {
        self.state.borrow_mut().ppi_mut().read(address & 3)
    }

    fn write_port(&mut self, address: u16, value: u8) {
        self.state.borrow_mut().ppi_mut().write(address & 3, value);
    }
}
