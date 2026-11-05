//! Host-attached cartridge image. The machine maps a window over these bytes.

use std::cell::RefCell;
use std::rc::Rc;

use crate::Device;

/// Shared cartridge image. Attach binds bytes; eject clears them.
#[derive(Clone)]
pub struct Cartridge {
    bytes: Rc<RefCell<Option<Vec<u8>>>>,
}

impl Cartridge {
    /// Empty slot.
    pub fn new() -> Self {
        Self {
            bytes: Rc::new(RefCell::new(None)),
        }
    }

    /// Bind `bytes` as the attached image.
    pub fn attach(&self, bytes: Vec<u8>) {
        *self.bytes.borrow_mut() = Some(bytes);
    }

    /// Drop the attached image.
    pub fn eject(&self) {
        *self.bytes.borrow_mut() = None;
    }

    /// True while an image is bound.
    pub fn attached(&self) -> bool {
        self.bytes.borrow().is_some()
    }

    /// Borrow the image bytes for a mapper or window read.
    pub fn with_ref<R>(&self, f: impl FnOnce(Option<&[u8]>) -> R) -> R {
        let guard = self.bytes.borrow();
        f(guard.as_deref())
    }
}

impl Default for Cartridge {
    fn default() -> Self {
        Self::new()
    }
}

/// Read-only memory window over a [`Cartridge`]. Empty reads float at `0xFF`.
#[derive(Clone)]
pub struct CartridgeMap {
    cart: Cartridge,
}

impl CartridgeMap {
    /// Window that serves `cart` at the guest range the machine attaches.
    pub fn new(cart: Cartridge) -> Self {
        Self { cart }
    }

    /// The cartridge image this window reads.
    pub fn cartridge(&self) -> Cartridge {
        self.cart.clone()
    }
}

impl Device for CartridgeMap {
    fn read(&mut self, address: u16) -> u8 {
        self.cart.with_ref(|image| match image {
            Some(bytes) => bytes.get(usize::from(address)).copied().unwrap_or(0xFF),
            None => 0xFF,
        })
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn is_read_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Cartridge, CartridgeMap};
    use crate::{Cpu, Machine, Z80};

    #[test]
    fn an_attached_image_reads_at_the_mapped_base_and_eject_floats() {
        let cart = Cartridge::new();
        let map = CartridgeMap::new(cart.clone());
        let mut machine = Machine::new(Box::new(Z80::new()) as Box<dyn Cpu>);
        machine
            .attach_device(0x8000, 0x8004, map)
            .expect("cartridge window");
        machine.set_cartridge(cart.clone());

        let bus = machine.bus();
        assert_eq!(bus.borrow_mut().read(0x8000), 0xFF);
        cart.attach(vec![0xC3, 0x00, 0x80]);
        assert_eq!(bus.borrow_mut().read(0x8000), 0xC3);
        assert_eq!(bus.borrow_mut().read(0x8001), 0x00);
        bus.borrow_mut().write(0x8000, 0x00);
        assert_eq!(bus.borrow_mut().read(0x8000), 0xC3);
        cart.eject();
        assert_eq!(bus.borrow_mut().read(0x8000), 0xFF);
    }
}
