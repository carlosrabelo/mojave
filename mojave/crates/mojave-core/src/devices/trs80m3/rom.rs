//! 14 KiB ROM with the 16-byte latch window punched in at `0x37E0`.

use crate::{Device, Diskette};

use super::Fdc;

const SIZE: usize = 0x3800;
const PAGE: usize = 0x0400;
const READY: u8 = 0x3F;
const BUSY: u8 = 0xBF;

/// Read-only ROM image. The printer at `0x37E8`–`0x37E9` overlays that image;
/// the FDC overlays `0x37EC`–`0x37EF`. Other cassette and drive latches store a
/// write but still read as ROM.
pub struct Rom {
    data: Vec<u8>,
    select: u8,
    drive0: u8,
    cassette: u8,
    printer: u8,
    printer_busy: bool,
    fdc: Fdc,
}

impl Rom {
    /// 14 KiB of zeroed ROM. Latches idle. Private empty diskette.
    pub fn new() -> Self {
        Self::with_fdc(Fdc::new(Diskette::new()))
    }

    /// 14 KiB of zeroed ROM using `fdc` for the disk window.
    pub fn with_fdc(fdc: Fdc) -> Self {
        Self {
            data: vec![0; SIZE],
            select: 0,
            drive0: 0,
            cassette: 0,
            printer: 0,
            printer_busy: false,
            fdc,
        }
    }

    /// The floppy controller this ROM window drives.
    pub fn fdc(&self) -> Fdc {
        self.fdc.clone()
    }

    /// Set the printer busy flag. A guest write does not change it.
    pub fn set_busy(&mut self, busy: bool) {
        self.printer_busy = busy;
    }

    /// Last byte written to a write-only latch, when that offset is used.
    #[cfg(test)]
    pub fn stored(&self, address: u16) -> Option<u8> {
        match address {
            0x37E1 => Some(self.drive0),
            0x37E4 => Some(self.cassette),
            0x37EC => Some(self.fdc.status()),
            _ => None,
        }
    }
}

impl Default for Rom {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Rom {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x37E8 => {
                if self.printer_busy {
                    BUSY
                } else {
                    READY
                }
            }
            0x37E9 => self.printer,
            0x37EC => self.fdc.status(),
            0x37ED => self.fdc.track(),
            0x37EE => self.fdc.sector(),
            0x37EF => self.fdc.read_data(),
            _ => self.data.get(usize::from(address)).copied().unwrap_or(0),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x37E0 => self.select = value,
            0x37E1 => self.drive0 = value,
            0x37E4 => self.cassette = value,
            0x37E8 | 0x37E9 => self.printer = value,
            0x37EC => self.fdc.command(value),
            0x37ED => self.fdc.set_track(value),
            0x37EE => self.fdc.set_sector(value),
            0x37EF => self.fdc.write_data(value),
            _ => {}
        }
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        let offset = usize::from(offset);
        if offset >= self.data.len() {
            return;
        }
        let end = offset.saturating_add(bytes.len()).min(self.data.len());
        let count = end - offset;
        self.data[offset..end].copy_from_slice(&bytes[..count]);
    }

    fn reset(&mut self) {
        self.select = 0;
        self.drive0 = 0;
        self.cassette = 0;
        self.printer = 0;
        self.printer_busy = false;
        self.fdc.set_track(0);
        self.fdc.set_sector(1);
        if self.fdc.attached() {
            self.fdc.command(0x00);
        }
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        if offset >= SIZE - PAGE {
            return std::ptr::null_mut();
        }
        self.data.as_mut_ptr().wrapping_add(offset)
    }

    fn is_read_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Rom;
    use crate::devices::trs80m3::fdc::{IMAGE_LEN, STATUS_DRQ};

    #[test]
    fn unused_window_offset_returns_the_loaded_rom_byte() {
        let mut rom = Rom::new();
        let mut image = vec![0; super::SIZE];
        image[0x37E0] = 0x77;
        image[0x37E1] = 0x41;
        image[0x37E2] = 0x5A;
        image[0x37E4] = 0x02;
        image[0x37E8] = 0x99;
        image[0x37EB] = 0xCD;
        image[0x37EC] = 0x1B;
        image[0x37ED] = 0x02;
        image[0x37EE] = 0x21;
        image[0x37EF] = 0x02;
        rom.load(0, &image);
        assert_eq!(rom.read(0x37E2), 0x5A);
        rom.write(0x37E2, 0x00);
        assert_eq!(rom.read(0x37E2), 0x5A);
        assert_eq!(rom.read(0x37E8), 0x3F);
        rom.write(0x37E0, 0x12);
        rom.write(0x37E1, 0x33);
        rom.write(0x37E4, 0x44);
        assert_eq!(rom.read(0x37E0), 0x77);
        assert_eq!(rom.read(0x37E1), 0x41);
        assert_eq!(rom.read(0x37E4), 0x02);
        assert_eq!(rom.read(0x37EB), 0xCD);
        // Disk window is the FDC, not the ROM image under it.
        assert_eq!(rom.read(0x37EC) & 0x80, 0x80);
    }

    #[test]
    fn used_latches_store_and_the_fdc_reads_an_attached_sector() {
        let mut rom = Rom::new();
        assert_eq!(rom.read(0x37E0), 0);
        rom.write(0x37E0, 0x12);
        assert_eq!(rom.read(0x37E0), 0);
        rom.write(0x37E1, 0x33);
        assert_eq!(rom.stored(0x37E1), Some(0x33));
        assert_eq!(rom.read(0x37E1), 0);
        rom.write(0x37E4, 0x44);
        assert_eq!(rom.stored(0x37E4), Some(0x44));
        assert_eq!(rom.read(0x37E4), 0);

        let mut disk = vec![0; IMAGE_LEN];
        disk[0] = 0x11;
        disk[1] = 0x22;
        rom.fdc().disk().attach(disk);
        rom.write(0x37ED, 0);
        rom.write(0x37EE, 1);
        rom.write(0x37EC, 0x80);
        assert_eq!(rom.read(0x37EC) & STATUS_DRQ, STATUS_DRQ);
        assert_eq!(rom.read(0x37EF), 0x11);
        assert_eq!(rom.read(0x37EF), 0x22);

        rom.write(0x37E8, 0x41);
        assert_eq!(rom.read(0x37E8), 0x3F);
        assert_eq!(rom.read(0x37E9), 0x41);
        rom.set_busy(true);
        assert_eq!(rom.read(0x37E8), 0xBF);
        Device::reset(&mut rom);
        assert_eq!(rom.read(0x37E0), 0);
        assert_eq!(rom.read(0x37E8), 0x3F);
        assert_eq!(rom.read(0x37E9), 0);
        assert!(rom.fdc().attached());
    }
}
