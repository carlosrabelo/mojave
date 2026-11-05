//! 2 KiB work RAM and mapper-0 PRG/CHR over a cartridge image.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Cartridge, Device};

const RAM_SIZE: usize = 0x0800;
const CHR_SIZE: usize = 0x2000;
const HEADER: usize = 16;
const PRG_BANK: usize = 16_384;

/// Shared map state. Later tasks hang the PPU and APU off this.
pub struct MapState {
    ram: [u8; RAM_SIZE],
    cart: Cartridge,
    /// Cached PRG after the last successful attach parse.
    prg: Vec<u8>,
    /// 8 KiB CHR ROM or CHR RAM.
    chr: Vec<u8>,
    /// Vertical nametable mirroring when true; horizontal when false.
    vertical_mirroring: bool,
    /// Length of the bound image when `prg` was last filled (`0` = empty).
    mapped_len: usize,
}

impl MapState {
    fn new(cart: Cartridge) -> Self {
        Self {
            ram: [0; RAM_SIZE],
            cart,
            prg: Vec::new(),
            chr: vec![0; CHR_SIZE],
            vertical_mirroring: false,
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
        self.mapped_len = len;
        if len == 0 {
            self.prg.clear();
            self.chr.fill(0);
            self.vertical_mirroring = false;
            return;
        }
        self.cart.with_ref(|image| {
            let Some(bytes) = image else {
                return;
            };
            if bytes.len() < HEADER {
                self.prg.clear();
                return;
            }
            let prg_banks = usize::from(bytes[4]);
            let chr_banks = usize::from(bytes[5]);
            let prg_len = prg_banks.saturating_mul(PRG_BANK);
            let chr_len = chr_banks.saturating_mul(CHR_SIZE);
            if bytes.len() < HEADER + prg_len + chr_len {
                self.prg.clear();
                return;
            }
            self.vertical_mirroring = bytes[6] & 0x01 != 0;
            self.prg = bytes[HEADER..HEADER + prg_len].to_vec();
            self.chr = vec![0; CHR_SIZE];
            if chr_banks == 1 {
                self.chr
                    .copy_from_slice(&bytes[HEADER + prg_len..HEADER + prg_len + CHR_SIZE]);
            }
        });
    }

    fn prg_read(&self, address: u16) -> u8 {
        if self.prg.is_empty() {
            return 0xFF;
        }
        let offset = usize::from(address.wrapping_sub(0x8000));
        let index = if self.prg.len() == PRG_BANK {
            offset & (PRG_BANK - 1)
        } else {
            offset & (self.prg.len() - 1)
        };
        self.prg.get(index).copied().unwrap_or(0xFF)
    }
}

/// CPU map: RAM mirror through `$1FFF`, open bus elsewhere until later tasks,
/// mapper-0 PRG at `$8000`–`$FFFF`.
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

    /// Shared state for later PPU/APU wiring.
    pub fn state(&self) -> Rc<RefCell<MapState>> {
        Rc::clone(&self.state)
    }

    /// CHR bytes the PPU will fetch (8 KiB).
    pub fn chr(&self) -> Vec<u8> {
        self.state.borrow_mut().sync_cartridge();
        self.state.borrow().chr.clone()
    }

    /// True when the header selected vertical nametable mirroring.
    pub fn vertical_mirroring(&self) -> bool {
        self.state.borrow_mut().sync_cartridge();
        self.state.borrow().vertical_mirroring
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Map {
    fn read(&mut self, address: u16) -> u8 {
        let mut state = self.state.borrow_mut();
        state.sync_cartridge();
        match address {
            0x0000..=0x1FFF => state.ram[usize::from(address) & (RAM_SIZE - 1)],
            0x8000..=0xFFFF => state.prg_read(address),
            _ => 0xFF,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        let mut state = self.state.borrow_mut();
        state.sync_cartridge();
        if let 0x0000..=0x1FFF = address {
            state.ram[usize::from(address) & (RAM_SIZE - 1)] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Map;
    use crate::Device;

    fn nrom_16k(prg: &[u8], vertical: bool) -> Vec<u8> {
        let mut bytes = vec![0; 16 + 16_384];
        bytes[0..4].copy_from_slice(b"NES\x1a");
        bytes[4] = 1;
        bytes[5] = 0;
        bytes[6] = u8::from(vertical);
        bytes[16..16 + prg.len()].copy_from_slice(prg);
        bytes
    }

    #[test]
    fn ram_mirrors_through_1fff() {
        let mut map = Map::new();
        map.write(0x0000, 0xA5);
        assert_eq!(map.read(0x0000), 0xA5);
        assert_eq!(map.read(0x0800), 0xA5);
        assert_eq!(map.read(0x1000), 0xA5);
        assert_eq!(map.read(0x1800), 0xA5);
        map.write(0x1FFF, 0x5A);
        assert_eq!(map.read(0x07FF), 0x5A);
    }

    #[test]
    fn sixteen_kib_prg_mirrors_at_c000() {
        let mut map = Map::new();
        let mut prg = vec![0; 16_384];
        prg[0] = 0xEA;
        prg[0x3FFC] = 0x00;
        prg[0x3FFD] = 0x80;
        map.cartridge().attach(nrom_16k(&prg, false));
        assert_eq!(map.read(0x8000), 0xEA);
        assert_eq!(map.read(0xC000), 0xEA);
        assert_eq!(map.read(0xFFFC), 0x00);
        assert_eq!(map.read(0xFFFD), 0x80);
        assert!(!map.vertical_mirroring());
    }

    #[test]
    fn thirty_two_kib_prg_is_linear() {
        let mut map = Map::new();
        let mut bytes = vec![0; 16 + 32_768];
        bytes[0..4].copy_from_slice(b"NES\x1a");
        bytes[4] = 2;
        bytes[5] = 0;
        bytes[16] = 0x11;
        bytes[16 + 16_384] = 0x22;
        map.cartridge().attach(bytes);
        assert_eq!(map.read(0x8000), 0x11);
        assert_eq!(map.read(0xC000), 0x22);
    }

    #[test]
    fn eject_floats_prg() {
        let mut map = Map::new();
        map.cartridge().attach(nrom_16k(&[0x42], false));
        assert_eq!(map.read(0x8000), 0x42);
        map.cartridge().eject();
        assert_eq!(map.read(0x8000), 0xFF);
    }
}
