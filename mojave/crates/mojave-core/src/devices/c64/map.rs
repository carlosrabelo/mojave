//! 6510 port and the RAM/ROM windows. One device covers the whole address space.

use crate::Device;

const RAM_SIZE: usize = 0x1_0000;
const BASIC_SIZE: usize = 0x2000;
const KERNAL_SIZE: usize = 0x2000;
const CHARGEN_SIZE: usize = 0x1000;

const DDR_RESET: u8 = 0xEF;
const PORT_RESET: u8 = 0x37;

const LORAM: u8 = 0x01;
const HIRAM: u8 = 0x02;
const CHAREN: u8 = 0x04;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DWindow {
    Ram,
    Char,
    Io,
}

/// PLA-backed map: 64 KiB RAM, BASIC, KERNAL, character ROM, and the 6510 port.
pub struct Map {
    ram: Vec<u8>,
    basic: Vec<u8>,
    kernal: Vec<u8>,
    chargen: Vec<u8>,
    ddr: u8,
    port: u8,
    /// External levels on port bits whose direction is input. Sense idles high.
    port_in: u8,
}

impl Map {
    /// Direction `0xEF`, port `0x37` (BASIC, I/O, KERNAL). External inputs high.
    pub fn new() -> Self {
        Self {
            ram: vec![0; RAM_SIZE],
            basic: vec![0; BASIC_SIZE],
            kernal: vec![0; KERNAL_SIZE],
            chargen: vec![0; CHARGEN_SIZE],
            ddr: DDR_RESET,
            port: PORT_RESET,
            port_in: 0xFF,
        }
    }

    /// Set an external input level on the 6510 port (cassette sense and similar).
    pub fn set_port_input(&mut self, value: u8) {
        self.port_in = value;
    }

    fn effective_port(&self) -> u8 {
        (self.port & self.ddr) | (self.port_in & !self.ddr)
    }

    fn d_window(&self) -> DWindow {
        let bits = self.effective_port();
        let loram = bits & LORAM != 0;
        let hiram = bits & HIRAM != 0;
        let charen = bits & CHAREN != 0;
        if !loram && !hiram {
            DWindow::Ram
        } else if !charen {
            DWindow::Char
        } else {
            DWindow::Io
        }
    }

    fn basic_mapped(&self) -> bool {
        let bits = self.effective_port();
        bits & (LORAM | HIRAM) == LORAM | HIRAM
    }

    fn kernal_mapped(&self) -> bool {
        self.effective_port() & HIRAM != 0
    }

    fn read_a000(&self, offset: usize) -> u8 {
        if self.basic_mapped() {
            self.basic[offset]
        } else {
            self.ram[0xA000 + offset]
        }
    }

    fn read_d000(&self, offset: usize) -> u8 {
        match self.d_window() {
            DWindow::Ram => self.ram[0xD000 + offset],
            DWindow::Char => self.chargen[offset & (CHARGEN_SIZE - 1)],
            DWindow::Io => 0xFF,
        }
    }

    fn read_e000(&self, offset: usize) -> u8 {
        if self.kernal_mapped() {
            self.kernal[offset]
        } else {
            self.ram[0xE000 + offset]
        }
    }
}

impl Default for Map {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Map {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x0000 => self.ddr,
            0x0001 => self.effective_port(),
            0x0002..=0x9FFF | 0xC000..=0xCFFF => self.ram[usize::from(address)],
            0xA000..=0xBFFF => self.read_a000(usize::from(address) - 0xA000),
            0xD000..=0xDFFF => self.read_d000(usize::from(address) - 0xD000),
            0xE000..=0xFFFF => self.read_e000(usize::from(address) - 0xE000),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x0000 => self.ddr = value,
            0x0001 => self.port = value,
            0xD000..=0xDFFF if self.d_window() == DWindow::Io => {}
            _ => {
                // ROM-visible windows still write the RAM underneath.
                self.ram[usize::from(address)] = value;
            }
        }
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        for (i, byte) in bytes.iter().copied().enumerate() {
            let addr = offset.wrapping_add(i as u16);
            let index = usize::from(addr);
            self.ram[index] = byte;
            match addr {
                0xA000..=0xBFFF => {
                    let rom = usize::from(addr) - 0xA000;
                    if rom < BASIC_SIZE {
                        self.basic[rom] = byte;
                    }
                }
                0xD000..=0xDFFF => {
                    let rom = usize::from(addr) - 0xD000;
                    if rom < CHARGEN_SIZE {
                        self.chargen[rom] = byte;
                    }
                }
                0xE000..=0xFFFF => {
                    let rom = usize::from(addr) - 0xE000;
                    if rom < KERNAL_SIZE {
                        self.kernal[rom] = byte;
                    }
                }
                _ => {}
            }
        }
    }

    fn reset(&mut self) {
        self.ddr = DDR_RESET;
        self.port = PORT_RESET;
        self.port_in = 0xFF;
    }

    fn direct_pointer(&mut self, _offset: usize) -> *mut u8 {
        std::ptr::null_mut()
    }
}
