//! Fixed-length guest memory.
//!
//! Guest writes obey the read-only flag. `load` installs bytes anyway.

use crate::Device;

/// Physical memory. Bytes start at `0`.
pub struct Memory {
    data: Vec<u8>,
    read_only: bool,
}

impl Memory {
    /// `size` bytes, all `0`. `read_only` makes guest writes a no-op.
    pub fn new(size: usize, read_only: bool) -> Self {
        Self {
            data: vec![0; size],
            read_only,
        }
    }

    /// Install `bytes` at `offset`, even when the memory is read-only.
    ///
    /// Bytes that would land at or past the end are dropped. A start at or
    /// past the end writes nothing. Bytes before `offset` stay as they are.
    pub fn load(&mut self, offset: usize, bytes: &[u8]) {
        if offset >= self.data.len() {
            return;
        }
        let end = offset.saturating_add(bytes.len()).min(self.data.len());
        let count = end - offset;
        self.data[offset..end].copy_from_slice(&bytes[..count]);
    }
}

impl Device for Memory {
    fn read(&mut self, address: u16) -> u8 {
        self.data.get(usize::from(address)).copied().unwrap_or(0)
    }

    fn write(&mut self, address: u16, value: u8) {
        if self.read_only {
            return;
        }
        if let Some(slot) = self.data.get_mut(usize::from(address)) {
            *slot = value;
        }
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        Memory::load(self, usize::from(offset), bytes);
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        if offset < self.data.len() {
            self.data.as_mut_ptr().wrapping_add(offset)
        } else {
            std::ptr::null_mut()
        }
    }

    fn is_read_only(&self) -> bool {
        self.read_only
    }
}

#[cfg(test)]
mod tests {
    use super::Memory;
    use crate::Device;

    #[test]
    fn read_and_write_use_the_index_below_size() {
        let mut memory = Memory::new(4, false);
        memory.write(1, 0x3C);
        assert_eq!(memory.read(1), 0x3C);
        assert_eq!(memory.read(0), 0);
    }

    #[test]
    fn out_of_range_read_is_zero_and_write_changes_nothing() {
        let mut memory = Memory::new(2, false);
        memory.write(0, 0x11);
        memory.write(2, 0x22);
        memory.write(0xFFFF, 0x33);
        assert_eq!(memory.read(2), 0);
        assert_eq!(memory.read(0xFFFF), 0);
        assert_eq!(memory.read(0), 0x11);
    }

    #[test]
    fn guest_write_to_read_only_memory_changes_nothing() {
        let mut memory = Memory::new(2, true);
        assert!(memory.is_read_only());
        memory.write(0, 0xAB);
        assert_eq!(memory.read(0), 0);
    }

    #[test]
    fn load_bypasses_read_only_and_drops_the_tail() {
        let mut memory = Memory::new(4, true);
        memory.load(1, &[0x10, 0x20, 0x30, 0x40]);
        assert_eq!(memory.read(0), 0);
        assert_eq!(memory.read(1), 0x10);
        assert_eq!(memory.read(2), 0x20);
        assert_eq!(memory.read(3), 0x30);
    }

    #[test]
    fn load_at_or_past_the_end_writes_nothing() {
        let mut memory = Memory::new(2, false);
        memory.write(0, 0x55);
        memory.load(2, &[0x99]);
        memory.load(3, &[0x88]);
        assert_eq!(memory.read(0), 0x55);
        assert_eq!(memory.read(1), 0);
    }

    #[test]
    fn direct_pointer_names_the_byte_or_is_null() {
        let mut memory = Memory::new(3, false);
        let pointer = memory.direct_pointer(1);
        assert!(!pointer.is_null());
        unsafe {
            *pointer = 0x5A;
        }
        assert_eq!(memory.read(1), 0x5A);
        assert!(memory.direct_pointer(3).is_null());
    }

    #[test]
    fn read_only_memory_still_returns_a_pointer() {
        let mut memory = Memory::new(2, true);
        memory.load(0, &[0x42, 0x43]);
        let pointer = memory.direct_pointer(0);
        assert!(!pointer.is_null());
        assert!(memory.is_read_only());
        unsafe {
            assert_eq!(*pointer, 0x42);
        }
    }
}
