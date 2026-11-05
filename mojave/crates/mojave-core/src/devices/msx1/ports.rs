//! PPI, TMS9918A, and AY port windows over the shared map state.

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
        let mut state = self.state.borrow_mut();
        state.sync_ppi_inputs();
        // Port C high nibble stays an output in mode 0x82; overlay EAR on bit 7 for the tape path.
        let value = state.ppi_mut().read(address & 3);
        if address & 3 == 2 {
            let mut port_c = value;
            if state.cassette().ear() {
                port_c |= 0x80;
            } else {
                port_c &= !0x80;
            }
            return port_c;
        }
        value
    }

    fn write_port(&mut self, address: u16, value: u8) {
        let mut state = self.state.borrow_mut();
        state.ppi_mut().write(address & 3, value);
        state.sync_cassette_from_ppi();
        state.sync_ppi_inputs();
    }
}

/// Low-byte decode for `0x98` (data) and `0x99` (command).
#[derive(Clone)]
pub struct VdpPort {
    state: Rc<RefCell<MapState>>,
}

impl VdpPort {
    /// Forward port traffic to the TMS9918A inside `state`.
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

/// Low-byte decode for `0xA0` (select), `0xA1` (write), and `0xA2` (read).
#[derive(Clone)]
pub struct AyPort {
    state: Rc<RefCell<MapState>>,
}

impl AyPort {
    /// Forward port traffic to the AY inside `state`.
    pub fn new(state: Rc<RefCell<MapState>>) -> Self {
        Self { state }
    }
}

impl PortDevice for AyPort {
    fn read_port(&mut self, address: u16) -> u8 {
        match address & 3 {
            2 => self.state.borrow_mut().ay_mut().read_data(),
            _ => 0xFF,
        }
    }

    fn write_port(&mut self, address: u16, value: u8) {
        match address & 3 {
            0 => self.state.borrow_mut().ay_mut().select(value),
            1 => self.state.borrow_mut().ay_mut().write_data(value),
            _ => {}
        }
    }
}
