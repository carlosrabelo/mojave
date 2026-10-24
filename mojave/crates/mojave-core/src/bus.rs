//! Composite bus.
//!
//! Memory and port mappings are independent. An overlapping attach in one
//! space fails and leaves that space unchanged.

use crate::{Device, PortDevice};

/// A range overlaps a mapping already attached in the same address space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overlap;

impl std::fmt::Display for Overlap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("range overlaps an existing mapping")
    }
}

impl std::error::Error for Overlap {}

struct Mapping {
    start: u32,
    end: u32,
    device: Box<dyn Device>,
}

struct PortMapping {
    start: u32,
    end: u32,
    decode_low_byte: bool,
    device: Box<dyn PortDevice>,
}

/// Cached pointers for one 1 KiB page. Null means that path misses.
pub(crate) struct PagePointer {
    pub read: *mut u8,
    pub write: *mut u8,
}

impl PagePointer {
    fn miss() -> Self {
        Self {
            read: std::ptr::null_mut(),
            write: std::ptr::null_mut(),
        }
    }
}

/// Memory and port address spaces.
pub struct Bus {
    memory: Vec<Mapping>,
    ports: Vec<PortMapping>,
}

impl Bus {
    /// Empty bus. Every memory or port read floats at `0xFF`.
    pub fn new() -> Self {
        Self {
            memory: Vec::new(),
            ports: Vec::new(),
        }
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

    /// Fetch one opcode byte. Unmapped addresses return `0xFF`.
    pub fn fetch(&mut self, address: u16) -> u8 {
        match self.locate(address) {
            Some((index, offset)) => self.memory[index].device.fetch(offset),
            None => 0xFF,
        }
    }

    /// Write one byte. Unmapped addresses change nothing.
    pub fn write(&mut self, address: u16, value: u8) {
        if let Some((index, offset)) = self.locate(address) {
            self.memory[index].device.write(offset, value);
        }
    }

    /// Install `bytes` into the device that contains `address`.
    ///
    /// The device sees `address - start`. Bytes past that device are dropped.
    /// An unmapped `address` changes nothing.
    pub fn load(&mut self, address: u16, bytes: &[u8]) {
        if let Some((index, offset)) = self.locate(address) {
            self.memory[index].device.load(offset, bytes);
        }
    }

    /// Pointers for the 1 KiB page that starts at `page_start`.
    ///
    /// The page is cached when one mapping covers that byte and the last byte
    /// of the page, and `direct_pointer` of the first byte is non-null. A
    /// read-only mapping leaves the write pointer null.
    pub(crate) fn page_pointer(&mut self, page_start: u16) -> PagePointer {
        let last = page_start | 0x03FF;
        let Some((start_index, offset)) = self.locate(page_start) else {
            return PagePointer::miss();
        };
        let Some((end_index, _)) = self.locate(last) else {
            return PagePointer::miss();
        };
        if start_index != end_index {
            return PagePointer::miss();
        }
        let pointer = self.memory[start_index]
            .device
            .direct_pointer(usize::from(offset));
        if pointer.is_null() {
            return PagePointer::miss();
        }
        if self.memory[start_index].device.is_read_only() {
            PagePointer {
                read: pointer,
                write: std::ptr::null_mut(),
            }
        } else {
            PagePointer {
                read: pointer,
                write: pointer,
            }
        }
    }

    /// Map `device` over the port range `[start, end_exclusive)`.
    ///
    /// `decode_low_byte` is false unless the caller sets it. Lookup tries an
    /// exact range match in attach order, then low-byte mappings. An exact
    /// match passes `port - start`. A low-byte match passes
    /// `(port & 0xFF) - start`.
    pub fn attach_port(
        &mut self,
        start: u16,
        end_exclusive: u16,
        decode_low_byte: bool,
        device: impl PortDevice + 'static,
    ) -> Result<(), Overlap> {
        let start = u32::from(start);
        let end = exclusive_end(end_exclusive);
        if self
            .ports
            .iter()
            .any(|mapping| overlaps(start, end, mapping.start, mapping.end))
        {
            return Err(Overlap);
        }
        self.ports.push(PortMapping {
            start,
            end,
            decode_low_byte,
            device: Box::new(device),
        });
        Ok(())
    }

    /// Read one port. Unmapped ports return `0xFF`.
    pub fn read_port(&mut self, port: u16) -> u8 {
        match self.locate_port(port) {
            Some((index, offset)) => self.ports[index].device.read_mapped_port(port, offset),
            None => 0xFF,
        }
    }

    /// Write one port. Unmapped ports change nothing.
    pub fn write_port(&mut self, port: u16, value: u8) {
        if let Some((index, offset)) = self.locate_port(port) {
            self.ports[index]
                .device
                .write_mapped_port(port, offset, value);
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

    fn locate_port(&self, port: u16) -> Option<(usize, u16)> {
        let address = u32::from(port);
        if let Some((index, offset)) = exact_offset(&self.ports, address) {
            return Some((index, offset));
        }
        let low = u32::from(port & 0xFF);
        self.ports.iter().enumerate().find_map(|(index, mapping)| {
            if mapping.decode_low_byte && low >= mapping.start && low < mapping.end {
                Some((index, (low - mapping.start) as u16))
            } else {
                None
            }
        })
    }
}

fn exact_offset(mappings: &[PortMapping], address: u32) -> Option<(usize, u16)> {
    mappings.iter().enumerate().find_map(|(index, mapping)| {
        if address >= mapping.start && address < mapping.end {
            Some((index, (address - mapping.start) as u16))
        } else {
            None
        }
    })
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
    use crate::{Memory, PortDevice};

    struct PortBytes {
        data: Vec<u8>,
    }

    impl PortBytes {
        fn new(size: usize) -> Self {
            Self {
                data: vec![0; size],
            }
        }
    }

    impl PortDevice for PortBytes {
        fn read_port(&mut self, address: u16) -> u8 {
            self.data.get(usize::from(address)).copied().unwrap_or(0)
        }

        fn write_port(&mut self, address: u16, value: u8) {
            if let Some(slot) = self.data.get_mut(usize::from(address)) {
                *slot = value;
            }
        }
    }

    #[test]
    fn unmapped_read_floats_and_unmapped_write_changes_nothing() {
        let mut bus = Bus::new();
        bus.write(0x1234, 0x42);
        assert_eq!(bus.read(0x1234), 0xFF);
        assert_eq!(bus.fetch(0x1234), 0xFF);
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

    #[test]
    fn a_memory_write_does_not_appear_on_the_same_port() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x0010, Memory::new(0x10, false))
            .unwrap();
        bus.attach_port(0x0000, 0x0010, false, PortBytes::new(0x10))
            .unwrap();
        bus.write(0x05, 0x11);
        bus.write_port(0x05, 0x22);
        assert_eq!(bus.read(0x05), 0x11);
        assert_eq!(bus.read_port(0x05), 0x22);
    }

    #[test]
    fn an_exact_port_match_passes_port_minus_start() {
        let mut bus = Bus::new();
        bus.attach_port(0x0100, 0x0200, false, PortBytes::new(0x100))
            .unwrap();
        bus.write_port(0x0150, 0x77);
        assert_eq!(bus.read_port(0x0150), 0x77);
        assert_eq!(bus.read_port(0x0100), 0);
        assert_eq!(bus.read_port(0x0050), 0xFF);
    }

    #[test]
    fn a_port_overlap_fails_and_keeps_the_port_mappings() {
        let mut bus = Bus::new();
        bus.attach_memory(0x0000, 0x0010, Memory::new(0x10, false))
            .unwrap();
        bus.write(0x0000, 0x11);
        bus.attach_port(0x0000, 0x0010, false, PortBytes::new(0x10))
            .unwrap();
        bus.write_port(0x0000, 0x21);
        let rejected = bus.attach_port(0x0008, 0x0020, false, PortBytes::new(0x18));
        assert!(rejected.is_err());
        assert_eq!(bus.read(0x0000), 0x11);
        assert_eq!(bus.read_port(0x0000), 0x21);
        assert_eq!(bus.read_port(0x0010), 0xFF);
    }

    #[test]
    fn adjacent_port_ranges_are_both_legal() {
        let mut bus = Bus::new();
        bus.attach_port(0x0000, 0x0010, false, PortBytes::new(0x10))
            .unwrap();
        bus.attach_port(0x0010, 0x0020, false, PortBytes::new(0x10))
            .unwrap();
        bus.write_port(0x000F, 0x11);
        bus.write_port(0x0010, 0x22);
        assert_eq!(bus.read_port(0x000F), 0x11);
        assert_eq!(bus.read_port(0x0010), 0x22);
        assert_eq!(bus.read_port(0x0020), 0xFF);
    }

    #[test]
    fn a_zero_port_end_runs_through_ffff() {
        let mut bus = Bus::new();
        bus.attach_port(0xFFF0, 0x0000, false, PortBytes::new(16))
            .unwrap();
        bus.write_port(0xFFFF, 0x44);
        assert_eq!(bus.read_port(0xFFFF), 0x44);
        assert_eq!(bus.read_port(0xFFEF), 0xFF);
    }

    #[test]
    fn low_byte_decode_is_off_unless_the_caller_sets_it() {
        let mut bus = Bus::new();
        bus.attach_port(0x00F0, 0x00F5, false, PortBytes::new(5))
            .unwrap();
        bus.write_port(0x00F3, 0xA3);
        bus.write_port(0xC1F4, 0xA4);
        assert_eq!(bus.read_port(0x00F3), 0xA3);
        assert_eq!(bus.read_port(0xC1F4), 0xFF);
        assert_eq!(bus.read_port(0x00F4), 0);
    }

    #[test]
    fn a_low_byte_mapping_matches_the_low_byte_after_exact_misses() {
        let mut bus = Bus::new();
        bus.attach_port(0x00F0, 0x00F5, true, PortBytes::new(5))
            .unwrap();
        bus.write_port(0xC1F4, 0xA4);
        bus.write_port(0x00F3, 0xA3);
        bus.write_port(0x08FF, 0x99);
        assert_eq!(bus.read_port(0xC1F4), 0xA4);
        assert_eq!(bus.read_port(0x00F4), 0xA4);
        assert_eq!(bus.read_port(0x00F3), 0xA3);
        assert_eq!(bus.read_port(0xC1F3), 0xA3);
        assert_eq!(bus.read_port(0x00F0), 0);
        assert_eq!(bus.read_port(0x08FF), 0xFF);
    }

    #[test]
    fn an_exact_port_match_wins_over_an_earlier_low_byte_mapping() {
        let mut bus = Bus::new();
        bus.attach_port(0x00F0, 0x00F5, true, PortBytes::new(5))
            .unwrap();
        bus.attach_port(0xC1F4, 0xC1F5, false, PortBytes::new(1))
            .unwrap();
        bus.write_port(0x00F4, 0x11);
        bus.write_port(0xC1F4, 0x22);
        assert_eq!(bus.read_port(0x00F4), 0x11);
        assert_eq!(bus.read_port(0xC1F4), 0x22);
    }
}
