//! EAR input and MIC output. No tape moves.

use std::cell::RefCell;
use std::rc::Rc;

/// The bit the guest writes to MIC.
const MIC_BIT: u8 = 0x01;

struct Levels {
    ear: bool,
    mic: bool,
}

/// Idle EAR is high. A write stores MIC. Nothing plays or records.
#[derive(Clone)]
pub struct Cassette {
    levels: Rc<RefCell<Levels>>,
}

impl Cassette {
    /// EAR high, MIC low.
    pub fn new() -> Self {
        Self {
            levels: Rc::new(RefCell::new(Levels {
                ear: true,
                mic: false,
            })),
        }
    }

    /// EAR input. Idle is high.
    pub fn ear(&self) -> bool {
        self.levels.borrow().ear
    }

    /// MIC output stored from the last guest write.
    pub fn mic(&self) -> bool {
        self.levels.borrow().mic
    }

    /// Store MIC from bit 0 of `value`. EAR does not change.
    pub fn write(&self, value: u8) {
        self.levels.borrow_mut().mic = value & MIC_BIT != 0;
    }

    /// EAR high, MIC low.
    pub fn reset(&self) {
        let mut levels = self.levels.borrow_mut();
        levels.ear = true;
        levels.mic = false;
    }
}

impl Default for Cassette {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::Cassette;

    #[test]
    fn idle_ear_is_high_and_a_write_stores_mic() {
        let tape = Cassette::new();
        assert!(tape.ear());
        assert!(!tape.mic());
        tape.write(0x01);
        assert!(tape.mic());
        assert!(tape.ear());
        tape.write(0x00);
        assert!(!tape.mic());
        assert!(tape.ear());
        tape.write(0x01);
        tape.reset();
        assert!(tape.ear());
        assert!(!tape.mic());
    }
}
