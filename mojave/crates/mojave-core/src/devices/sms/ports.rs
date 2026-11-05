//! VDP and PSG port windows over the shared map state.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, PortDevice};

use super::map::MapState;

/// Low-byte decode for `0xBE` (data) and `0xBF` (control).
#[derive(Clone)]
pub struct VdpPort {
    state: Rc<RefCell<MapState>>,
}

impl VdpPort {
    /// Forward port traffic to the VDP inside `state`.
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl PortDevice for VdpPort {
    fn read_port(&mut self, address: u16) -> u8 {
        self.state.borrow_mut().vdp_mut().read(address & 1)
    }

    fn write_port(&mut self, address: u16, value: u8) {
        self.state.borrow_mut().vdp_mut().write(address & 1, value);
    }
}

/// Low-byte decode for `0x7E` and `0x7F`. Both hit the same PSG.
#[derive(Clone)]
pub struct PsgPort {
    state: Rc<RefCell<MapState>>,
}

impl PsgPort {
    /// Forward port traffic to the PSG inside `state`.
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl PortDevice for PsgPort {
    fn read_port(&mut self, _address: u16) -> u8 {
        self.state.borrow_mut().psg_mut().read(0)
    }

    fn write_port(&mut self, _address: u16, value: u8) {
        self.state.borrow_mut().psg_mut().write(0, value);
    }
}

/// Low-byte decode for `0xDC` and `0xDD`.
#[derive(Clone)]
pub struct PadsPort {
    state: Rc<RefCell<MapState>>,
}

impl PadsPort {
    /// Forward port reads to the pads inside `state`.
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl PortDevice for PadsPort {
    fn read_port(&mut self, address: u16) -> u8 {
        let pads = self.state.borrow().pads().clone();
        match address & 1 {
            0 => pads.read_dc(),
            _ => pads.read_dd(),
        }
    }

    fn write_port(&mut self, _address: u16, _value: u8) {}
}
