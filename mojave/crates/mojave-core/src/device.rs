//! A guest device on the memory bus.
//!
//! `tick` receives the guest cycles just consumed. It does not see wall time.

/// Memory-space device. `reset` and `tick` do nothing unless a device overrides them.
pub trait Device {
    /// Read one byte at a device-local address.
    fn read(&mut self, address: u16) -> u8;

    /// Instruction fetch at a device-local address. The default is [`Device::read`].
    fn fetch(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    /// Write one byte at a device-local address.
    fn write(&mut self, address: u16, value: u8);

    /// Install host bytes at a device-local offset. The default changes nothing.
    fn load(&mut self, _offset: u16, _bytes: &[u8]) {}

    /// Restore the device to its power-on state. The default changes nothing.
    fn reset(&mut self) {}

    /// Advance the device by the guest cycles just consumed. The default changes nothing.
    fn tick(&mut self, _cycles: u32) {}

    /// Pointer to the byte at `offset`, or null when the device has no flat store.
    fn direct_pointer(&mut self, _offset: usize) -> *mut u8 {
        std::ptr::null_mut()
    }

    /// When true, a later CPU must not publish this device as a writable page.
    fn is_read_only(&self) -> bool {
        false
    }

    /// True while this device is asserting the maskable interrupt line.
    fn irq(&self) -> bool {
        false
    }

    /// True while this device is asserting the NMI line.
    fn nmi(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::Device;

    struct Storage {
        cell: u8,
    }

    impl Device for Storage {
        fn read(&mut self, _address: u16) -> u8 {
            self.cell
        }

        fn write(&mut self, _address: u16, value: u8) {
            self.cell = value;
        }
    }

    struct Counting {
        cell: u8,
        cycles: u32,
        calls: u32,
        resets: u32,
    }

    impl Device for Counting {
        fn read(&mut self, _address: u16) -> u8 {
            self.cell
        }

        fn write(&mut self, _address: u16, value: u8) {
            self.cell = value;
        }

        fn reset(&mut self) {
            self.resets += 1;
        }

        fn tick(&mut self, cycles: u32) {
            self.calls += 1;
            self.cycles += cycles;
        }
    }

    #[test]
    fn default_tick_and_reset_leave_the_byte_in_place() {
        let mut device = Storage { cell: 0 };
        device.write(0, 0x3C);
        device.tick(4);
        device.tick(7);
        device.reset();
        assert_eq!(device.read(0), 0x3C);
    }

    #[test]
    fn default_pointer_is_null_and_the_device_is_writable() {
        let mut device = Storage { cell: 0 };
        assert!(device.direct_pointer(0).is_null());
        assert!(!device.is_read_only());
    }

    #[test]
    fn two_ticks_accumulate_the_cycles_they_were_given() {
        let mut device = Counting {
            cell: 0,
            cycles: 0,
            calls: 0,
            resets: 0,
        };
        device.write(1, 0xA5);
        device.tick(4);
        device.tick(7);
        device.reset();
        assert_eq!(device.read(1), 0xA5);
        assert_eq!(device.calls, 2);
        assert_eq!(device.cycles, 11);
        assert_eq!(device.resets, 1);
    }
}
