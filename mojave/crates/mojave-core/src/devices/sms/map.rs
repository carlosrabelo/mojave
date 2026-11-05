//! 8 KiB work RAM and an unpaged 32 KiB or 48 KiB cartridge window.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Cartridge, Device};

const RAM_SIZE: usize = 0x2000;
const ROM_32K: usize = 0x8000;
const ROM_48K: usize = 0xC000;

/// Shared map state. The map device and later video/audio share this.
pub struct MapState {
    ram: [u8; RAM_SIZE],
    cart: Cartridge,
    rom: Vec<u8>,
    /// Length of the bound image when `rom` was last filled (`0` = empty).
    mapped_len: usize,
}

impl MapState {
    fn new(cart: Cartridge) -> Self {
        Self {
            ram: [0; RAM_SIZE],
            cart,
            rom: Vec::new(),
            mapped_len: 0,
        }
    }

    fn sync_cartridge(&mut self) {
        let len = self
            .cart
            .with_ref(|image| image.map(<[u8]>::len).unwrap_or(0));
        if len == self.mapped_len {
            return;
        }
        if len != 0 && len != ROM_32K && len != ROM_48K {
            // Leave the previous map in place until media rejects the size.
            return;
        }
        self.mapped_len = len;
        if len == 0 {
            self.rom.clear();
            return;
        }
        self.cart.with_ref(|image| {
            if let Some(bytes) = image {
                self.rom = bytes.to_vec();
            }
        });
    }

    fn rom_read(&self, address: u16) -> u8 {
        self.rom.get(usize::from(address)).copied().unwrap_or(0xFF)
    }

    fn cpu_read(&mut self, address: u16) -> u8 {
        self.sync_cartridge();
        match address {
            0x0000..=0xBFFF => self.rom_read(address),
            0xC000..=0xFFFF => self.ram[usize::from(address) & (RAM_SIZE - 1)],
        }
    }

    fn cpu_write(&mut self, address: u16, value: u8) {
        self.sync_cartridge();
        if let 0xC000..=0xFFFF = address {
            self.ram[usize::from(address) & (RAM_SIZE - 1)] = value;
        }
    }
}

/// CPU map over work RAM and an unpaged cartridge.
#[derive(Clone)]
pub struct Map {
    state: Rc<RefCell<MapState>>,
}

impl Map {
    /// Empty RAM and an empty cartridge slot.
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

    /// Shared state for later video and tests.
    pub fn state(&self) -> Rc<RefCell<MapState>> {
        Rc::clone(&self.state)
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

    fn reset(&mut self) {
        let mut state = self.state.borrow_mut();
        state.ram.fill(0);
        state.mapped_len = usize::MAX;
        state.sync_cartridge();
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{Map, ROM_32K, ROM_48K};

    #[test]
    fn ram_mirrors_across_c000_and_e000() {
        let mut map = Map::new();
        map.write(0xC010, 0x5A);
        assert_eq!(map.read(0xE010), 0x5A);
        map.write(0xE020, 0xA5);
        assert_eq!(map.read(0xC020), 0xA5);
    }

    #[test]
    fn a_32k_image_maps_linearly_and_past_it_floats() {
        let mut map = Map::new();
        let mut image = vec![0xFF; ROM_32K];
        image[0] = 0xC3;
        image[1] = 0x00;
        image[2] = 0x01;
        map.cartridge().attach(image);
        assert_eq!(map.read(0x0000), 0xC3);
        assert_eq!(map.read(0x0002), 0x01);
        assert_eq!(map.read(0x8000), 0xFF);
        map.cartridge().eject();
        assert_eq!(map.read(0x0000), 0xFF);
    }

    #[test]
    fn a_48k_image_fills_through_bfff() {
        let mut map = Map::new();
        let mut image = vec![0x00; ROM_48K];
        image[0xBFFF] = 0x42;
        map.cartridge().attach(image);
        assert_eq!(map.read(0xBFFF), 0x42);
        map.write(0xBFFF, 0x99);
        assert_eq!(map.read(0xBFFF), 0x42);
    }
}
