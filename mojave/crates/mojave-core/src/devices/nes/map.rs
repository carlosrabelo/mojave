//! 2 KiB work RAM, mapper-0 PRG/CHR, PPU, and APU behind one CPU map.

use std::cell::RefCell;
use std::rc::Rc;

use crate::devices::apu::Apu;
use crate::devices::ppu::Ppu;
use crate::{Cartridge, Device};

use super::controllers::Pads;

const RAM_SIZE: usize = 0x0800;
const CHR_SIZE: usize = 0x2000;
const HEADER: usize = 16;
const PRG_BANK: usize = 16_384;

/// Shared map state. The map device, video drawer, and tests share this.
pub struct MapState {
    ram: [u8; RAM_SIZE],
    cart: Cartridge,
    prg: Vec<u8>,
    /// Length of the bound image when `prg` was last filled (`0` = empty).
    mapped_len: usize,
    ppu: Ppu,
    apu: Apu,
    pads: Pads,
}

impl MapState {
    fn new(cart: Cartridge) -> Self {
        Self {
            ram: [0; RAM_SIZE],
            cart,
            prg: Vec::new(),
            mapped_len: 0,
            ppu: Ppu::new(),
            apu: Apu::new(),
            pads: Pads::new(),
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
            self.ppu.vram_mut().fill(0);
            self.ppu.set_chr_writable(true);
            self.ppu.set_nametable_mirroring(false);
            return;
        }
        let mut prg = Vec::new();
        let mut chr = vec![0u8; CHR_SIZE];
        let mut vertical = false;
        let mut chr_rom = false;
        self.cart.with_ref(|image| {
            let Some(bytes) = image else {
                return;
            };
            if bytes.len() < HEADER {
                return;
            }
            let prg_banks = usize::from(bytes[4]);
            let chr_banks = usize::from(bytes[5]);
            let prg_len = prg_banks.saturating_mul(PRG_BANK);
            let chr_len = chr_banks.saturating_mul(CHR_SIZE);
            if bytes.len() < HEADER + prg_len + chr_len {
                return;
            }
            vertical = bytes[6] & 0x01 != 0;
            prg = bytes[HEADER..HEADER + prg_len].to_vec();
            if chr_banks == 1 {
                chr.copy_from_slice(&bytes[HEADER + prg_len..HEADER + prg_len + CHR_SIZE]);
                chr_rom = true;
            }
        });
        self.prg = prg;
        self.ppu.set_nametable_mirroring(vertical);
        self.ppu.set_chr_writable(!chr_rom);
        {
            let mut vram = self.ppu.vram_mut();
            vram[0..CHR_SIZE].copy_from_slice(&chr);
            vram[CHR_SIZE..].fill(0);
        }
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

    fn cpu_read(&mut self, address: u16) -> u8 {
        self.sync_cartridge();
        match address {
            0x0000..=0x1FFF => self.ram[usize::from(address) & (RAM_SIZE - 1)],
            0x2000..=0x3FFF => self.ppu.read(address),
            0x4000..=0x4013 | 0x4015 => self.apu.read(address - 0x4000),
            0x4016 => self.pads.read(0),
            0x4017 => self.pads.read(1),
            0x8000..=0xFFFF => self.prg_read(address),
            _ => 0xFF,
        }
    }

    fn cpu_write(&mut self, address: u16, value: u8) {
        self.sync_cartridge();
        match address {
            0x0000..=0x1FFF => {
                self.ram[usize::from(address) & (RAM_SIZE - 1)] = value;
            }
            0x2000..=0x3FFF => self.ppu.write(address, value),
            0x4000..=0x4013 | 0x4015 => self.apu.write(address - 0x4000, value),
            0x4014 => self.oam_dma(value),
            0x4016 => self.pads.write_strobe(value),
            0x4017 => self.apu.write(0x17, value),
            _ => {}
        }
    }

    fn oam_dma(&mut self, page: u8) {
        let base = u16::from(page) << 8;
        let mut bytes = [0u8; 256];
        for (i, slot) in bytes.iter_mut().enumerate() {
            let addr = base.wrapping_add(i as u16);
            *slot = match addr {
                0x0000..=0x1FFF => self.ram[usize::from(addr) & (RAM_SIZE - 1)],
                0x8000..=0xFFFF => self.prg_read(addr),
                _ => 0xFF,
            };
        }
        self.ppu.load_oam(&bytes);
    }

    /// PPU for tests and the video drawer.
    pub fn ppu_mut(&mut self) -> &mut Ppu {
        self.sync_cartridge();
        &mut self.ppu
    }

    /// APU for tests.
    pub fn apu_mut(&mut self) -> &mut Apu {
        &mut self.apu
    }
}

/// CPU map over RAM, PPU, APU, and mapper-0 PRG.
#[derive(Clone)]
pub struct Map {
    state: Rc<RefCell<MapState>>,
}

impl Map {
    /// Empty RAM, empty cartridge, idle PPU and APU.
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

    /// Shared pads the host bridge drives.
    pub fn pads(&self) -> Pads {
        self.state.borrow().pads.clone()
    }

    /// Shared state for video and tests.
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

    fn tick(&mut self, cycles: u32) {
        let mut state = self.state.borrow_mut();
        state.ppu.tick(cycles);
        state.apu.tick(cycles);
    }

    fn reset(&mut self) {
        let mut state = self.state.borrow_mut();
        state.ram.fill(0);
        state.ppu.reset();
        state.apu.reset();
        state.mapped_len = usize::MAX; // force CHR reload after reset
        state.sync_cartridge();
    }

    fn irq(&self) -> bool {
        self.state.borrow().apu.irq()
    }

    fn nmi(&self) -> bool {
        self.state.borrow().ppu.nmi()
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

    #[test]
    fn apu_period_latches_at_4000() {
        let mut map = Map::new();
        map.write(0x4002, 0x34);
        map.write(0x4003, 0x12);
        map.write(0x4015, 0x01);
        assert_eq!(
            map.state().borrow_mut().apu_mut().pulse_timer_load(0),
            0x234
        );
    }
}
