//! WD1793-style floppy for Model III. JV1 image, ports and memory-mapped latches.

use std::cell::RefCell;
use std::rc::Rc;

use crate::Diskette;

/// Tracks in a Model III single-sided JV1 image.
pub const TRACKS: usize = 40;
/// Sectors per track. The sector register uses 1..=18.
pub const SECTORS_PER_TRACK: usize = 18;
/// Bytes in one sector.
pub const SECTOR_SIZE: usize = 256;
/// Exact `.dsk` length this controller accepts.
pub const IMAGE_LEN: usize = TRACKS * SECTORS_PER_TRACK * SECTOR_SIZE;

const STATUS_BUSY: u8 = 0x01;
pub(crate) const STATUS_DRQ: u8 = 0x02;
const STATUS_NOT_FOUND: u8 = 0x10;
pub(crate) const STATUS_NOT_READY: u8 = 0x80;

struct State {
    disk: Diskette,
    track: u8,
    sector: u8,
    status: u8,
    buffer: Vec<u8>,
    offset: usize,
    writing: bool,
}

impl State {
    fn new(disk: Diskette) -> Self {
        Self {
            disk,
            track: 0,
            sector: 1,
            status: STATUS_NOT_READY,
            buffer: Vec::new(),
            offset: 0,
            writing: false,
        }
    }

    fn refresh_ready(&mut self) {
        if self.disk.attached() {
            if self.status & STATUS_NOT_READY != 0 && self.buffer.is_empty() && !self.writing {
                self.status = 0;
            }
        } else {
            self.status = STATUS_NOT_READY;
            self.buffer.clear();
            self.offset = 0;
            self.writing = false;
        }
    }

    fn sector_offset(&self) -> Option<usize> {
        let track = usize::from(self.track);
        let sector = usize::from(self.sector);
        if track >= TRACKS || !(1..=SECTORS_PER_TRACK).contains(&sector) {
            return None;
        }
        Some((track * SECTORS_PER_TRACK + (sector - 1)) * SECTOR_SIZE)
    }
}

/// Shared floppy controller. Clone shares the same registers and image.
#[derive(Clone)]
pub struct Fdc {
    state: Rc<RefCell<State>>,
}

impl Fdc {
    /// Controller bound to `disk`.
    pub fn new(disk: Diskette) -> Self {
        Self {
            state: Rc::new(RefCell::new(State::new(disk))),
        }
    }

    /// The diskette image this controller reads.
    pub fn disk(&self) -> Diskette {
        self.state.borrow().disk.clone()
    }

    /// True while an image is bound.
    pub fn attached(&self) -> bool {
        self.state.borrow().disk.attached()
    }

    /// Status register (command port / `0x37EC` read).
    pub fn status(&self) -> u8 {
        let mut state = self.state.borrow_mut();
        state.refresh_ready();
        state.status
    }

    /// Track register.
    pub fn track(&self) -> u8 {
        self.state.borrow().track
    }

    /// Sector register.
    pub fn sector(&self) -> u8 {
        self.state.borrow().sector
    }

    /// Write the track register.
    pub fn set_track(&self, value: u8) {
        self.state.borrow_mut().track = value;
    }

    /// Write the sector register.
    pub fn set_sector(&self, value: u8) {
        self.state.borrow_mut().sector = value;
    }

    /// Execute a command byte (write to status/command).
    pub fn command(&self, value: u8) {
        let mut state = self.state.borrow_mut();
        state.writing = false;
        state.buffer.clear();
        state.offset = 0;
        state.refresh_ready();
        if !state.disk.attached() {
            state.status = STATUS_NOT_READY;
            return;
        }
        match value & 0xF0 {
            0x00 => {
                state.track = 0;
                state.status = 0x04;
            }
            0x80 => {
                let Some(start) = state.sector_offset() else {
                    state.status = STATUS_NOT_FOUND;
                    return;
                };
                let loaded = state.disk.with_ref(|image| {
                    image.map(|bytes| bytes[start..start + SECTOR_SIZE].to_vec())
                });
                let Some(buffer) = loaded else {
                    state.status = STATUS_NOT_READY;
                    return;
                };
                state.buffer = buffer;
                state.offset = 0;
                state.status = STATUS_DRQ;
            }
            0xA0 => {
                if state.sector_offset().is_none() {
                    state.status = STATUS_NOT_FOUND;
                    return;
                }
                state.buffer = vec![0; SECTOR_SIZE];
                state.offset = 0;
                state.writing = true;
                state.status = STATUS_DRQ | STATUS_BUSY;
            }
            _ => {
                state.status = STATUS_NOT_FOUND;
            }
        }
    }

    /// Read the data register.
    pub fn read_data(&self) -> u8 {
        let mut state = self.state.borrow_mut();
        if state.writing || state.buffer.is_empty() {
            return 0xFF;
        }
        let value = state.buffer.get(state.offset).copied().unwrap_or(0xFF);
        state.offset = state.offset.saturating_add(1);
        if state.offset >= state.buffer.len() {
            state.status &= !STATUS_DRQ;
            state.status &= !STATUS_BUSY;
            state.buffer.clear();
            state.offset = 0;
        } else {
            state.status |= STATUS_DRQ;
        }
        value
    }

    /// Write the data register.
    pub fn write_data(&self, value: u8) {
        let mut state = self.state.borrow_mut();
        if !state.writing {
            return;
        }
        if state.offset < state.buffer.len() {
            let offset = state.offset;
            state.buffer[offset] = value;
            state.offset = offset + 1;
        }
        if state.offset >= SECTOR_SIZE {
            let Some(start) = state.sector_offset() else {
                state.status = STATUS_NOT_FOUND;
                state.writing = false;
                return;
            };
            let buffer = state.buffer.clone();
            state.disk.with_mut(|image| {
                if let Some(bytes) = image {
                    bytes[start..start + SECTOR_SIZE].copy_from_slice(&buffer);
                }
            });
            state.writing = false;
            state.buffer.clear();
            state.offset = 0;
            state.status = 0;
        } else {
            state.status = STATUS_DRQ | STATUS_BUSY;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Diskette;

    use super::{Fdc, IMAGE_LEN, SECTOR_SIZE, STATUS_DRQ, STATUS_NOT_READY};

    fn image_with_marker(track: usize, sector: usize, marker: u8) -> Vec<u8> {
        let mut bytes = vec![0; IMAGE_LEN];
        let start = (track * 18 + (sector - 1)) * SECTOR_SIZE;
        bytes[start] = marker;
        bytes[start + 1] = marker.wrapping_add(1);
        bytes
    }

    #[test]
    fn read_sector_returns_jv1_bytes_through_the_data_register() {
        let disk = Diskette::new();
        let fdc = Fdc::new(disk.clone());
        assert_eq!(fdc.status(), STATUS_NOT_READY);
        disk.attach(image_with_marker(2, 3, 0xA5));
        fdc.set_track(2);
        fdc.set_sector(3);
        fdc.command(0x80);
        assert_eq!(fdc.status() & STATUS_DRQ, STATUS_DRQ);
        assert_eq!(fdc.read_data(), 0xA5);
        assert_eq!(fdc.read_data(), 0xA6);
        for _ in 2..SECTOR_SIZE {
            let _ = fdc.read_data();
        }
        assert_eq!(fdc.status() & STATUS_DRQ, 0);
    }

    #[test]
    fn a_bad_sector_sets_not_found_and_eject_clears_ready() {
        let disk = Diskette::new();
        let fdc = Fdc::new(disk.clone());
        disk.attach(vec![0; IMAGE_LEN]);
        fdc.set_track(0);
        fdc.set_sector(0);
        fdc.command(0x80);
        assert_eq!(fdc.status() & 0x10, 0x10);
        assert!(fdc.attached());
        disk.eject();
        assert!(!fdc.attached());
        assert_eq!(fdc.status(), STATUS_NOT_READY);
    }
}
