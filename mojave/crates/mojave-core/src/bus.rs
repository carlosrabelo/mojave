//! Composite memory bus.
//!
//! Mappings are half-open. An overlapping attach fails and leaves the bus unchanged.

use crate::Device;

/// A memory range overlaps a range already on the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overlap;

impl std::fmt::Display for Overlap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("memory range overlaps an existing mapping")
    }
}

impl std::error::Error for Overlap {}

struct Mapping {
    start: u32,
    end: u32,
    device: Box<dyn Device>,
}

/// Memory address space. Port I/O is a separate space.
pub struct Bus {
    memory: Vec<Mapping>,
}

impl Bus {
    /// Empty bus. Every read floats at `0xFF`.
    pub fn new() -> Self {
        Self { memory: Vec::new() }
    }

    /// Map `device` over `[start, end_exclusive)`.
    ///
    /// An `end_exclusive` of `0` runs through `0xFFFF` (exclusive end 65536).
    /// The device sees `address - start`.
    pub fn attach_memory(
        &mut self,
        start: u16,
        end_exclusive: u16,
        device: impl Device + 'static,
    ) -> Result<(), Overlap> {
        let start = u32::from(start);
        let end = exclusive_end(end_exclusive);
        if self
            .memory
            .iter()
            .any(|mapping| overlaps(start, end, mapping.start, mapping.end))
        {
            return Err(Overlap);
        }
        self.memory.push(Mapping {
            start,
            end,
            device: Box::new(device),
        });
        Ok(())
    }

    /// Read one byte. Unmapped addresses return `0xFF`.
    pub fn read(&mut self, address: u16) -> u8 {
        match self.locate(address) {
            Some((index, offset)) => self.memory[index].device.read(offset),
            None => 0xFF,
        }
    }

    /// Write one byte. Unmapped addresses change nothing.
    pub fn write(&mut self, address: u16, value: u8) {
        if let Some((index, offset)) = self.locate(address) {
            self.memory[index].device.write(offset, value);
        }
    }

    fn locate(&self, address: u16) -> Option<(usize, u16)> {
        let address = u32::from(address);
        self.memory.iter().enumerate().find_map(|(index, mapping)| {
            if address >= mapping.start && address < mapping.end {
                Some((index, (address - mapping.start) as u16))
            } else {
                None
            }
        })
    }
}

impl Default for Bus {
    fn default() -> Self {
        Self::new()
    }
}

/// `0` means the range runs through `0xFFFF`.
fn exclusive_end(end_exclusive: u16) -> u32 {
    if end_exclusive == 0 {
        65536
    } else {
        u32::from(end_exclusive)
    }
}

fn overlaps(start: u32, end: u32, other_start: u32, other_end: u32) -> bool {
    start < end && other_start < other_end && start < other_end && other_start < end
}

#[cfg(test)]
mod tests {
    use super::Bus;
    use crate::Memory;

    #[test]
    fn unmapped_read_floats_and_unmapped_write_changes_nothing() {
        let mut bus = Bus::new();
        bus.write(0x1234, 0x42);
        assert_eq!(bus.read(0x1234), 0xFF);
        assert_eq!(bus.read(0), 0xFF);
    }

    #[test]
    fn device_sees_the_offset_from_the_start_of_its_range() {
        let mut bus = Bus::new();
        bus.attach_memory(0x4000, 0x4004, Memory::new(4, false))
            .unwrap();
        bus.write(0x4002, 0xAB);
        assert_eq!(bus.read(0x4002), 0xAB);
        assert_eq!(bus.read(0x4000), 0);
        assert_eq!(bus.read(0x0002), 0xFF);
    }

    #[test]
    fn adjacent_ranges_are_both_legal() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x0010, Memory::new(0x10, false))
            .unwrap();
        bus.attach_memory(0x0010, 0x0020, Memory::new(0x10, false))
            .unwrap();
        bus.write(0x000F, 0x11);
        bus.write(0x0010, 0x22);
        assert_eq!(bus.read(0x000F), 0x11);
        assert_eq!(bus.read(0x0010), 0x22);
        assert_eq!(bus.read(0x001F), 0);
        assert_eq!(bus.read(0x0020), 0xFF);
    }

    #[test]
    fn overlap_fails_and_keeps_the_mappings_already_attached() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x0010, Memory::new(0x10, false))
            .unwrap();
        bus.write(0x0000, 0x11);
        let rejected = bus.attach_memory(0x0008, 0x0020, Memory::new(0x18, false));
        assert!(rejected.is_err());
        assert_eq!(bus.read(0x0000), 0x11);
        assert_eq!(bus.read(0x0010), 0xFF);
        bus.write(0x0000, 0x22);
        assert_eq!(bus.read(0x0000), 0x22);
    }

    #[test]
    fn a_range_contained_in_another_overlaps() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0010, 0x0020, Memory::new(0x10, false))
            .unwrap();
        assert!(
            bus.attach_memory(0x0012, 0x0014, Memory::new(2, false))
                .is_err()
        );
        assert_eq!(bus.read(0x0012), 0);
    }

    #[test]
    fn end_exclusive_zero_covers_through_ffff() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x0000, Memory::new(65536, false))
            .unwrap();
        bus.write(0x0000, 0x10);
        bus.write(0xFFFF, 0x20);
        assert_eq!(bus.read(0x0000), 0x10);
        assert_eq!(bus.read(0xFFFF), 0x20);
        assert!(
            bus.attach_memory(0x8000, 0x8001, Memory::new(1, false))
                .is_err()
        );
    }

    #[test]
    fn the_upper_half_may_use_a_zero_end_beside_the_lower_half() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x8000, Memory::new(0x8000, false))
            .unwrap();
        bus.attach_memory(0x8000, 0x0000, Memory::new(0x8000, false))
            .unwrap();
        bus.write(0x7FFF, 0x31);
        bus.write(0x8000, 0x32);
        bus.write(0xFFFF, 0x33);
        assert_eq!(bus.read(0x7FFF), 0x31);
        assert_eq!(bus.read(0x8000), 0x32);
        assert_eq!(bus.read(0xFFFF), 0x33);
    }
}
