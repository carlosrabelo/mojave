//! Host-attached diskette image bytes. Controllers decode the layout.

use std::cell::RefCell;
use std::rc::Rc;

/// Shared diskette image. Attach binds bytes; eject clears them.
#[derive(Clone)]
pub struct Diskette {
    bytes: Rc<RefCell<Option<Vec<u8>>>>,
}

impl Diskette {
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

    /// Borrow the image bytes for a controller read or write.
    pub fn with_mut<R>(&self, f: impl FnOnce(Option<&mut Vec<u8>>) -> R) -> R {
        let mut guard = self.bytes.borrow_mut();
        f(guard.as_mut())
    }

    /// Borrow the image bytes for a controller read.
    pub fn with_ref<R>(&self, f: impl FnOnce(Option<&[u8]>) -> R) -> R {
        let guard = self.bytes.borrow();
        f(guard.as_deref())
    }
}

impl Default for Diskette {
    fn default() -> Self {
        Self::new()
    }
}
