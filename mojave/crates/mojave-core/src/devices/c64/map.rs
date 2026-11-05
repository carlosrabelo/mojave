//! 6510 port, RAM/ROM windows, and the I/O chips behind one map device.

use std::cell::RefCell;
use std::rc::Rc;

use crate::devices::cia6526::Cia6526;
use crate::devices::sid::Sid;
use crate::devices::vic_ii::VicIi;
use crate::{Cassette, Device, Diskette};

use super::CLOCK_HZ;
use super::d64::{self, SECTOR_SIZE};
use super::keyboard::KeyMatrix;

const RAM_SIZE: usize = 0x1_0000;
const BASIC_SIZE: usize = 0x2000;
const KERNAL_SIZE: usize = 0x2000;
const CHARGEN_SIZE: usize = 0x1000;
const COLOR_LEN: usize = 1000;
const COLOR_PAD: usize = 0x400 - COLOR_LEN;
const BANK_LEN: usize = 0x4000;

const DDR_RESET: u8 = 0xEF;
const PORT_RESET: u8 = 0x37;

const LORAM: u8 = 0x01;
const HIRAM: u8 = 0x02;
const CHAREN: u8 = 0x04;
const CAS_WRITE: u8 = 0x08;
const CAS_SENSE: u8 = 0x10;
const CAS_MOTOR: u8 = 0x20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DWindow {
    Ram,
    Char,
    Io,
}

/// Shared PLA and chip state. The map device and the video drawer both hold this.
pub struct MapState {
    ram: Vec<u8>,
    basic: Vec<u8>,
    kernal: Vec<u8>,
    chargen: Vec<u8>,
    color_pad: [u8; COLOR_PAD],
    ddr: u8,
    port: u8,
    /// External levels on port bits whose direction is input. Bit 4 follows EAR.
    port_in: u8,
    /// Latched motor line (`0` = on). Stored only; does not gate play.
    #[allow(dead_code)]
    motor_on: bool,
    tape: Cassette,
    disk: Diskette,
    vic: VicIi,
    sid: Sid,
    cia1: Cia6526,
    cia2: Cia6526,
    keys: KeyMatrix,
    last_raster: u16,
}

impl MapState {
    fn new() -> Self {
        let mut sid = Sid::new();
        sid.set_clock_hz(CLOCK_HZ);
        Self {
            ram: vec![0; RAM_SIZE],
            basic: vec![0; BASIC_SIZE],
            kernal: vec![0; KERNAL_SIZE],
            chargen: vec![0; CHARGEN_SIZE],
            color_pad: [0; COLOR_PAD],
            ddr: DDR_RESET,
            port: PORT_RESET,
            port_in: 0xFF,
            motor_on: false,
            tape: Cassette::new(),
            disk: Diskette::new(),
            vic: VicIi::new(),
            sid,
            cia1: Cia6526::new(),
            cia2: Cia6526::new(),
            keys: KeyMatrix::new(),
            last_raster: 0,
        }
    }

    fn sync_keyboard(&mut self) {
        let columns = self.cia1.output_pins(0);
        let rows = self.keys.rows_for(columns);
        self.cia1.set_input(1, rows);
    }

    fn sync_cassette_sense(&mut self) {
        let ear = u8::from(self.tape.ear()) << 4;
        self.port_in = (self.port_in & !CAS_SENSE) | ear;
    }

    fn write_port(&mut self, value: u8) {
        self.port = value;
        self.tape.write(u8::from(value & CAS_WRITE != 0));
        self.motor_on = value & CAS_MOTOR == 0;
    }

    fn effective_port(&mut self) -> u8 {
        self.sync_cassette_sense();
        (self.port & self.ddr) | (self.port_in & !self.ddr)
    }

    fn pla_bits(&self) -> u8 {
        (self.port & self.ddr) | (self.port_in & !self.ddr)
    }

    fn d_window(&self) -> DWindow {
        let bits = self.pla_bits();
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
        self.pla_bits() & (LORAM | HIRAM) == LORAM | HIRAM
    }

    fn kernal_mapped(&self) -> bool {
        self.pla_bits() & HIRAM != 0
    }

    fn read_a000(&self, offset: usize) -> u8 {
        if self.basic_mapped() {
            self.basic[offset]
        } else {
            self.ram[0xA000 + offset]
        }
    }

    fn read_e000(&self, offset: usize) -> u8 {
        if self.kernal_mapped() {
            self.kernal[offset]
        } else {
            self.ram[0xE000 + offset]
        }
    }

    fn read_io(&mut self, offset: usize) -> u8 {
        match offset {
            0x000..=0x3FF => self.vic.read(offset as u16),
            0x400..=0x7FF => self.sid.read((offset - 0x400) as u16),
            0x800..=0xBE7 => self.vic.color_mut()[offset - 0x800] & 0x0F,
            0xBE8..=0xBFF => self.color_pad[offset - 0xBE8],
            0xC00..=0xCFF => {
                self.sync_keyboard();
                self.cia1.read((offset - 0xC00) as u16)
            }
            0xD00..=0xDFF => self.cia2.read((offset - 0xD00) as u16),
            _ => 0xFF,
        }
    }

    fn write_io(&mut self, offset: usize, value: u8) {
        match offset {
            0x000..=0x3FF => self.vic.write(offset as u16, value),
            0x400..=0x7FF => self.sid.write((offset - 0x400) as u16, value),
            0x800..=0xBE7 => self.vic.color_mut()[offset - 0x800] = value & 0x0F,
            0xBE8..=0xBFF => self.color_pad[offset - 0xBE8] = value,
            0xC00..=0xCFF => {
                self.cia1.write((offset - 0xC00) as u16, value);
                self.sync_keyboard();
            }
            0xD00..=0xDFF => self.cia2.write((offset - 0xD00) as u16, value),
            _ => {}
        }
    }

    fn read_d000(&mut self, offset: usize) -> u8 {
        match self.d_window() {
            DWindow::Ram => self.ram[0xD000 + offset],
            DWindow::Char => self.chargen[offset & (CHARGEN_SIZE - 1)],
            DWindow::Io => self.read_io(offset),
        }
    }

    /// Fill the VIC-II bank from RAM, CIA 2 bank bits, and character ROM overlays.
    ///
    /// Char ROM appears at bank offset `$1000`–`$1FFF` (absolute `$1000` in bank 0,
    /// `$9000` in bank 2).
    pub fn sync_vic_bank(&mut self) {
        let bank_sel = (!self.cia2.read(0)) & 0x03;
        let base = usize::from(bank_sel) * BANK_LEN;
        {
            let mut bank = self.vic.bank_mut();
            bank.copy_from_slice(&self.ram[base..base + BANK_LEN]);
            bank[0x1000..0x2000].copy_from_slice(&self.chargen);
        }
    }

    /// VIC-II chip for the frame drawer.
    pub fn vic_mut(&mut self) -> &mut VicIi {
        &mut self.vic
    }

    fn tick_chips(&mut self, cycles: u32) {
        self.tape.tick(cycles);
        self.sync_cassette_sense();
        self.vic.tick(cycles);
        self.sid.tick(cycles);
        self.cia1.tick(cycles);
        self.cia2.tick(cycles);
        let raster = self.vic.raster();
        if raster < self.last_raster {
            self.sync_vic_bank();
        }
        self.last_raster = raster;
    }
}

/// PLA-backed map covering the whole address space, with VIC-II, SID, and both CIAs.
#[derive(Clone)]
pub struct Map {
    state: Rc<RefCell<MapState>>,
}

impl Map {
    /// Direction `0xEF`, port `0x37`, chips reset, SID clocked at the PAL rate.
    pub fn new() -> Self {
        Self {
            state: Rc::new(RefCell::new(MapState::new())),
        }
    }

    /// Shared state for the video drawer.
    pub fn state(&self) -> Rc<RefCell<MapState>> {
        Rc::clone(&self.state)
    }

    /// Cassette latch the session transport drives.
    pub fn cassette(&self) -> Cassette {
        self.state.borrow().tape.clone()
    }

    /// Diskette image the session attaches.
    pub fn diskette(&self) -> Diskette {
        self.state.borrow().disk.clone()
    }

    /// Shared keyboard matrix the host bridge drives.
    pub fn keys(&self) -> KeyMatrix {
        self.state.borrow().keys.clone()
    }

    /// Sector shortcut over an attached `.d64`. Empty or out of range is `None`.
    pub fn read_sector(&self, track: u8, sector: u8) -> Option<[u8; SECTOR_SIZE]> {
        let disk = self.state.borrow().disk.clone();
        d64::read_sector(&disk, track, sector)
    }

    /// Set external input levels on the 6510 port. Bit 4 is overwritten by EAR.
    pub fn set_port_input(&mut self, value: u8) {
        self.state.borrow_mut().port_in = value;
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
        match address {
            0x0000 => state.ddr,
            0x0001 => state.effective_port(),
            0x0002..=0x9FFF | 0xC000..=0xCFFF => state.ram[usize::from(address)],
            0xA000..=0xBFFF => state.read_a000(usize::from(address) - 0xA000),
            0xD000..=0xDFFF => state.read_d000(usize::from(address) - 0xD000),
            0xE000..=0xFFFF => state.read_e000(usize::from(address) - 0xE000),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        let mut state = self.state.borrow_mut();
        match address {
            0x0000 => state.ddr = value,
            0x0001 => state.write_port(value),
            0xD000..=0xDFFF if state.d_window() == DWindow::Io => {
                state.write_io(usize::from(address) - 0xD000, value);
            }
            _ => {
                state.ram[usize::from(address)] = value;
            }
        }
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        let mut state = self.state.borrow_mut();
        for (i, byte) in bytes.iter().copied().enumerate() {
            let addr = offset.wrapping_add(i as u16);
            let index = usize::from(addr);
            state.ram[index] = byte;
            match addr {
                0xA000..=0xBFFF => {
                    let rom = usize::from(addr) - 0xA000;
                    if rom < BASIC_SIZE {
                        state.basic[rom] = byte;
                    }
                }
                0xD000..=0xDFFF => {
                    let rom = usize::from(addr) - 0xD000;
                    if rom < CHARGEN_SIZE {
                        state.chargen[rom] = byte;
                    }
                }
                0xE000..=0xFFFF => {
                    let rom = usize::from(addr) - 0xE000;
                    if rom < KERNAL_SIZE {
                        state.kernal[rom] = byte;
                    }
                }
                _ => {}
            }
        }
    }

    fn reset(&mut self) {
        let mut state = self.state.borrow_mut();
        state.ddr = DDR_RESET;
        state.write_port(PORT_RESET);
        state.port_in = 0xFF;
        state.color_pad = [0; COLOR_PAD];
        state.last_raster = 0;
        Device::reset(&mut state.tape);
        Device::reset(&mut state.vic);
        Device::reset(&mut state.sid);
        Device::reset(&mut state.cia1);
        Device::reset(&mut state.cia2);
        state.sid.set_clock_hz(CLOCK_HZ);
        state.sync_cassette_sense();
        state.sync_vic_bank();
    }

    fn tick(&mut self, cycles: u32) {
        self.state.borrow_mut().tick_chips(cycles);
    }

    fn irq(&self) -> bool {
        let state = self.state.borrow();
        state.vic.irq() || state.cia1.irq()
    }

    fn nmi(&self) -> bool {
        self.state.borrow().cia2.irq()
    }

    fn direct_pointer(&mut self, _offset: usize) -> *mut u8 {
        std::ptr::null_mut()
    }
}
