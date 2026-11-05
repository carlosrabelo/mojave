//! Four primary slots, PPI slot select, BIOS, RAM, and cartridge.

use std::cell::RefCell;
use std::rc::Rc;

use crate::devices::ay38910::Ay38910;
use crate::devices::ppi8255::Ppi8255;
use crate::devices::tms9918a::Tms9918a;
use crate::{Cartridge, Cassette, Device};

use super::keyboard::KeyMatrix;

const CAS_MOTOR: u8 = 0x10;
const CAS_WRITE: u8 = 0x20;
const CAS_EAR: u8 = 0x80;

const BIOS_SIZE: usize = 0x8000;
const RAM_SIZE: usize = 0x1_0000;
const CART_BASE: u16 = 0x4000;
const ROM_8K: usize = 0x2000;
const ROM_16K: usize = 0x4000;
const ROM_32K: usize = 0x8000;

/// Shared map state. The map device and ports share this.
pub struct MapState {
    bios: Vec<u8>,
    ram: Vec<u8>,
    cart: Cartridge,
    cart_rom: Vec<u8>,
    /// Length of the bound cartridge image when `cart_rom` was last filled (`0` = empty).
    mapped_len: usize,
    ppi: Ppi8255,
    vdp: Tms9918a,
    ay: Ay38910,
    keys: KeyMatrix,
    tape: Cassette,
}

impl MapState {
    fn new(cart: Cartridge) -> Self {
        let mut ay = Ay38910::new();
        ay.set_port_input(0, 0xFF);
        ay.set_port_input(1, 0xFF);
        Self {
            bios: vec![0xFF; BIOS_SIZE],
            ram: vec![0; RAM_SIZE],
            cart,
            cart_rom: Vec::new(),
            mapped_len: 0,
            ppi: Ppi8255::new(),
            vdp: Tms9918a::new(),
            ay,
            keys: KeyMatrix::new(),
            tape: Cassette::new(),
        }
    }

    fn sync_cartridge(&mut self) {
        let len = self
            .cart
            .with_ref(|image| image.map(<[u8]>::len).unwrap_or(0));
        if len == self.mapped_len {
            return;
        }
        if len != 0 && len != ROM_8K && len != ROM_16K && len != ROM_32K {
            return;
        }
        self.mapped_len = len;
        if len == 0 {
            self.cart_rom.clear();
            return;
        }
        self.cart.with_ref(|image| {
            if let Some(bytes) = image {
                self.cart_rom = bytes.to_vec();
            }
        });
    }

    /// PPI for ports and tests.
    pub fn ppi_mut(&mut self) -> &mut Ppi8255 {
        &mut self.ppi
    }

    /// TMS9918A for ports, video, and tests.
    pub fn vdp_mut(&mut self) -> &mut Tms9918a {
        &mut self.vdp
    }

    /// AY-3-8910 for ports and tests.
    pub fn ay_mut(&mut self) -> &mut Ay38910 {
        &mut self.ay
    }

    /// Keyboard matrix the host bridge drives.
    pub fn keys(&self) -> KeyMatrix {
        self.keys.clone()
    }

    /// Cassette the session media path drives.
    pub fn cassette(&self) -> Cassette {
        self.tape.clone()
    }

    /// Refresh PPI port B from the selected keyboard row and overlay EAR on port C.
    pub fn sync_ppi_inputs(&mut self) {
        let row = self.ppi.latch(2) & 0x0F;
        self.ppi.set_input(1, self.keys.row_byte(row));
        let mut port_c = self.ppi.latch(2);
        if self.tape.ear() {
            port_c |= CAS_EAR;
        } else {
            port_c &= !CAS_EAR;
        }
        self.ppi.set_input(2, port_c);
    }

    /// Drive cassette MIC from port C bit 5 after a PPI write.
    pub fn sync_cassette_from_ppi(&mut self) {
        let port_c = self.ppi.latch(2);
        self.tape.write(u8::from(port_c & CAS_WRITE != 0));
        let _motor_off = port_c & CAS_MOTOR != 0;
    }

    /// Install BIOS bytes starting at slot 0 address 0. Longer images are truncated.
    pub fn load_bios(&mut self, bytes: &[u8]) {
        self.bios.fill(0xFF);
        let n = bytes.len().min(BIOS_SIZE);
        self.bios[..n].copy_from_slice(&bytes[..n]);
    }

    fn slot_select(&self) -> u8 {
        if self.ppi.port_a_is_input() {
            0
        } else {
            self.ppi.latch(0)
        }
    }

    fn page_slot(&self, address: u16) -> u8 {
        let page = (address >> 14) as u8;
        (self.slot_select() >> (page * 2)) & 0x03
    }

    fn cart_read(&self, address: u16) -> u8 {
        if address < CART_BASE {
            return 0xFF;
        }
        let offset = usize::from(address - CART_BASE);
        self.cart_rom.get(offset).copied().unwrap_or(0xFF)
    }

    fn slot_read(&self, slot: u8, address: u16) -> u8 {
        match slot {
            0 => {
                let idx = usize::from(address);
                if idx < BIOS_SIZE {
                    self.bios[idx]
                } else {
                    0xFF
                }
            }
            1 => self.cart_read(address),
            2 => 0xFF,
            _ => self.ram[usize::from(address)],
        }
    }

    fn slot_write(&mut self, slot: u8, address: u16, value: u8) {
        if slot == 3 {
            self.ram[usize::from(address)] = value;
        }
    }

    fn cpu_read(&mut self, address: u16) -> u8 {
        self.sync_cartridge();
        let slot = self.page_slot(address);
        self.slot_read(slot, address)
    }

    fn cpu_write(&mut self, address: u16, value: u8) {
        self.sync_cartridge();
        let slot = self.page_slot(address);
        self.slot_write(slot, address, value);
    }
}

/// CPU map over the four primary slots and the PPI.
#[derive(Clone)]
pub struct Map {
    state: Rc<RefCell<MapState>>,
}

impl Map {
    /// Empty BIOS and RAM, empty cartridge, reset PPI.
    pub fn new() -> Self {
        let cart = Cartridge::new();
        Self {
            state: Rc::new(RefCell::new(MapState::new(cart))),
        }
    }

    /// Shared cartridge image the session attach path drives.
    pub fn cartridge(&self) -> Cartridge {
        self.state.borrow().cart.clone()
    }

    /// Shared state for ports and tests.
    pub fn state(&self) -> Rc<RefCell<MapState>> {
        Rc::clone(&self.state)
    }

    /// Shared keyboard matrix the host bridge drives.
    pub fn keys(&self) -> KeyMatrix {
        self.state.borrow().keys()
    }

    /// Shared cassette the session attach path drives.
    pub fn cassette(&self) -> Cassette {
        self.state.borrow().cassette()
    }

    /// Install BIOS bytes into slot 0.
    pub fn load_bios(&self, bytes: &[u8]) {
        self.state.borrow_mut().load_bios(bytes);
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Map {
    fn read(&mut self, address: u16) -> u8 {
        self.state.borrow_mut().cpu_read(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.state.borrow_mut().cpu_write(address, value);
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        let mut state = self.state.borrow_mut();
        for (i, byte) in bytes.iter().copied().enumerate() {
            let addr = offset.wrapping_add(i as u16);
            let index = usize::from(addr);
            state.ram[index] = byte;
            if index < BIOS_SIZE {
                state.bios[index] = byte;
            }
        }
    }

    fn tick(&mut self, cycles: u32) {
        let mut state = self.state.borrow_mut();
        state.ay.tick(cycles);
        state.tape.tick(cycles);
        state.sync_ppi_inputs();
    }

    fn reset(&mut self) {
        let mut state = self.state.borrow_mut();
        state.ram.fill(0);
        state.ppi.reset();
        state.vdp.reset();
        state.ay.reset();
        state.ay.set_port_input(0, 0xFF);
        state.ay.set_port_input(1, 0xFF);
        state.keys.clear();
        state.mapped_len = usize::MAX;
        state.sync_cartridge();
        state.sync_ppi_inputs();
    }

    fn irq(&self) -> bool {
        self.state.borrow().vdp.irq_pin()
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{Map, ROM_16K};

    #[test]
    fn reset_fetches_bios_in_slot_zero() {
        let mut map = Map::new();
        map.load_bios(&[0xC3, 0x00, 0x01]);
        assert_eq!(map.read(0x0000), 0xC3);
        assert_eq!(map.read(0x0002), 0x01);
    }

    #[test]
    fn a_port_a_write_maps_a_cartridge_byte_into_its_page() {
        let mut map = Map::new();
        let mut image = vec![0x00; ROM_16K];
        image[0] = 0x41;
        image[1] = 0x42;
        image[0x10] = 0x5A;
        map.cartridge().attach(image);

        // Before paging, every access is slot 0.
        assert_eq!(map.read(0x4010), 0xFF);

        let state = map.state();
        // Mode 0: A out, B in, C out → 0x82
        state.borrow_mut().ppi_mut().write_control(0x82);
        // Pages 0,1 → slot 0; page 1 is bits 2–3; wait page for 0x4000 is page 1.
        // page0 bits0-1, page1 bits2-3, page2 bits4-5, page3 bits6-7.
        // Map page 1 (0x4000) to slot 1: bits 2–3 = 01 → 0b00_00_01_00 = 0x04
        // Keep pages 0 at slot 0.
        state.borrow_mut().ppi_mut().write_a(0x04);
        assert_eq!(map.read(0x4010), 0x5A);

        // Page 0 still slot 0.
        map.load_bios(&[0xEE]);
        assert_eq!(map.read(0x0000), 0xEE);
    }

    #[test]
    fn ram_in_slot_three_is_writable_after_paging() {
        let mut map = Map::new();
        let state = map.state();
        state.borrow_mut().ppi_mut().write_control(0x82);
        // All pages → slot 3: 0b11_11_11_11
        state.borrow_mut().ppi_mut().write_a(0xFF);
        map.write(0x8000, 0xA5);
        assert_eq!(map.read(0x8000), 0xA5);
    }
}
