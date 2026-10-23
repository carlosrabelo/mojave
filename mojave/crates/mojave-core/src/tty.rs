//! Virtual TTY. RX is host to guest. TX is guest to host.
//!
//! Memory and port views share the buffers. Bit 0 of the address selects data
//! or status.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, PortDevice};

const CAPACITY: usize = 256;
const STATUS_RX_READY: u8 = 0x01;
const STATUS_TX_READY: u8 = 0x02;

struct Fifo {
    data: [u8; CAPACITY],
    read: u8,
    write: u8,
    len: usize,
}

impl Fifo {
    fn new() -> Self {
        Self {
            data: [0; CAPACITY],
            read: 0,
            write: 0,
            len: 0,
        }
    }

    fn push(&mut self, byte: u8) -> bool {
        if self.len == CAPACITY {
            return false;
        }
        self.data[usize::from(self.write)] = byte;
        self.write = self.write.wrapping_add(1);
        self.len += 1;
        true
    }

    fn pop(&mut self) -> Option<u8> {
        if self.len == 0 {
            return None;
        }
        let byte = self.data[usize::from(self.read)];
        self.read = self.read.wrapping_add(1);
        self.len -= 1;
        Some(byte)
    }

    fn clear(&mut self) {
        self.read = 0;
        self.write = 0;
        self.len = 0;
    }
}

struct Buffers {
    rx: Fifo,
    tx: Fifo,
}

/// Two 256-byte circular buffers. Clones share them.
#[derive(Clone)]
pub struct Tty {
    inner: Rc<RefCell<Buffers>>,
}

impl Tty {
    /// Empty RX and TX.
    pub fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(Buffers {
                rx: Fifo::new(),
                tx: Fifo::new(),
            })),
        }
    }

    /// Push one host byte into RX. The byte is dropped when RX is full.
    pub fn push_rx(&self, byte: u8) -> bool {
        self.inner.borrow_mut().rx.push(byte)
    }

    /// Pop one guest byte from TX. `None` when TX is empty.
    pub fn pop_tx(&self) -> Option<u8> {
        self.inner.borrow_mut().tx.pop()
    }

    /// Clear RX and TX.
    pub fn reset(&self) {
        let mut buffers = self.inner.borrow_mut();
        buffers.rx.clear();
        buffers.tx.clear();
    }

    fn read_register(&self, address: u16) -> u8 {
        let mut buffers = self.inner.borrow_mut();
        if (address & 1) == 0 {
            return buffers.rx.pop().unwrap_or(0);
        }
        let mut status = 0;
        if buffers.rx.len != 0 {
            status |= STATUS_RX_READY;
        }
        if buffers.tx.len != CAPACITY {
            status |= STATUS_TX_READY;
        }
        status
    }

    fn write_register(&self, address: u16, value: u8) {
        if (address & 1) != 0 {
            return;
        }
        self.inner.borrow_mut().tx.push(value);
    }
}

impl Default for Tty {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Tty {
    fn read(&mut self, address: u16) -> u8 {
        self.read_register(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.write_register(address, value);
    }

    fn reset(&mut self) {
        Tty::reset(self);
    }
}

impl PortDevice for Tty {
    fn read_port(&mut self, address: u16) -> u8 {
        self.read_register(address)
    }

    fn write_port(&mut self, address: u16, value: u8) {
        self.write_register(address, value);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use crate::{Bus, Device, Tty};

    fn mapped() -> (Tty, Rc<RefCell<Bus>>) {
        let tty = Tty::new();
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x1000, 0x1004, tty.clone())
            .unwrap();
        bus.borrow_mut()
            .attach_port(0x0000, 0x0002, false, tty.clone())
            .unwrap();
        (tty, bus)
    }

    #[test]
    fn port_and_memory_share_data_and_status() {
        let (tty, bus) = mapped();
        assert_eq!(bus.borrow_mut().read(0x1000), 0);
        assert_eq!(bus.borrow_mut().read(0x1001), 0x02);
        assert_eq!(bus.borrow_mut().read_port(0x01), 0x02);

        assert!(tty.push_rx(0x10));
        assert!(tty.push_rx(0x20));
        assert_eq!(bus.borrow_mut().read(0x1001), 0x03);
        assert_eq!(bus.borrow_mut().read(0x1000), 0x10);
        assert_eq!(bus.borrow_mut().read_port(0x00), 0x20);
        assert_eq!(bus.borrow_mut().read(0x1002), 0);
        assert_eq!(bus.borrow_mut().read_port(0x01), 0x02);

        bus.borrow_mut().write(0x1000, 0x41);
        bus.borrow_mut().write_port(0x00, 0x00);
        bus.borrow_mut().write_port(0x01, 0xFF);
        bus.borrow_mut().write(0x1002, 0x42);
        assert_eq!(tty.pop_tx(), Some(0x41));
        assert_eq!(tty.pop_tx(), Some(0x00));
        assert_eq!(tty.pop_tx(), Some(0x42));
        assert_eq!(tty.pop_tx(), None);
        assert_eq!(bus.borrow_mut().read(0x1003), 0x02);
    }

    #[test]
    fn a_full_buffer_drops_the_next_byte_and_reset_clears_both() {
        let (mut tty, bus) = mapped();
        for byte in 0u8..=255 {
            assert!(tty.push_rx(byte));
            bus.borrow_mut().write(0x1000, byte);
        }
        assert!(!tty.push_rx(0xAA));
        bus.borrow_mut().write(0x1000, 0xAA);
        assert_eq!(bus.borrow_mut().read(0x1001), 0x01);
        assert_eq!(bus.borrow_mut().read_port(0x01), 0x01);

        for expected in 0u8..=255 {
            assert_eq!(bus.borrow_mut().read_port(0x00), expected);
            assert_eq!(tty.pop_tx(), Some(expected));
        }
        assert_eq!(bus.borrow_mut().read(0x1000), 0);
        assert_eq!(tty.pop_tx(), None);

        assert!(tty.push_rx(0x11));
        bus.borrow_mut().write_port(0x00, 0x22);
        Device::reset(&mut tty);
        assert_eq!(bus.borrow_mut().read(0x1000), 0);
        assert_eq!(tty.pop_tx(), None);
        assert_eq!(bus.borrow_mut().read_port(0x01), 0x02);
    }
}
