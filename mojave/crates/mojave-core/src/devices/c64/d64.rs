//! Commodore `.d64` sector layout. Track and sector are 1-based / 0-based as on the 1541.

use crate::Diskette;

/// Bytes in one sector.
pub const SECTOR_SIZE: usize = 256;

/// Sectors per track for tracks 1..=40 (index 0 unused).
const SECTORS_PER_TRACK: [u8; 41] = [
    0, // unused
    21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, 21, // 1–17
    19, 19, 19, 19, 19, 19, 19, // 18–24
    18, 18, 18, 18, 18, 18, // 25–30
    17, 17, 17, 17, 17, // 31–35
    17, 17, 17, 17, 17, // 36–40
];

/// File offset of the first byte of `(track, sector)`, when the image can hold it.
pub fn sector_offset(track: u8, sector: u8, image_len: usize) -> Option<usize> {
    let max_track = if image_len >= 196_608 {
        40
    } else if image_len >= 174_848 {
        35
    } else {
        return None;
    };
    if track == 0 || track > max_track {
        return None;
    }
    let sectors = SECTORS_PER_TRACK[usize::from(track)];
    if sector >= sectors {
        return None;
    }
    let mut offset = 0usize;
    for t in 1..track {
        offset += usize::from(SECTORS_PER_TRACK[usize::from(t)]) * SECTOR_SIZE;
    }
    offset += usize::from(sector) * SECTOR_SIZE;
    if offset + SECTOR_SIZE > image_len {
        return None;
    }
    Some(offset)
}

/// Read one 256-byte sector from an attached `.d64`. Empty or out of range is `None`.
pub fn read_sector(disk: &Diskette, track: u8, sector: u8) -> Option<[u8; SECTOR_SIZE]> {
    disk.with_ref(|image| {
        let bytes = image?;
        let offset = sector_offset(track, sector, bytes.len())?;
        let mut out = [0u8; SECTOR_SIZE];
        out.copy_from_slice(&bytes[offset..offset + SECTOR_SIZE]);
        Some(out)
    })
}

#[cfg(test)]
mod tests {
    use super::{SECTOR_SIZE, read_sector, sector_offset};
    use crate::Diskette;

    #[test]
    fn track_1_sector_0_is_at_the_start_of_a_35_track_image() {
        assert_eq!(sector_offset(1, 0, 174_848), Some(0));
        assert_eq!(sector_offset(1, 20, 174_848), Some(20 * SECTOR_SIZE));
        assert_eq!(sector_offset(1, 21, 174_848), None);
        assert_eq!(sector_offset(18, 0, 174_848), Some(17 * 21 * SECTOR_SIZE));
        assert_eq!(sector_offset(36, 0, 174_848), None);
        assert_eq!(sector_offset(36, 0, 196_608), Some(174_848));
    }

    #[test]
    fn read_sector_returns_attached_bytes() {
        let disk = Diskette::new();
        assert!(read_sector(&disk, 1, 0).is_none());
        let mut image = vec![0u8; 174_848];
        image[0] = 0xAB;
        image[1] = 0xCD;
        disk.attach(image);
        let sector = read_sector(&disk, 1, 0).unwrap();
        assert_eq!(sector[0], 0xAB);
        assert_eq!(sector[1], 0xCD);
    }
}
