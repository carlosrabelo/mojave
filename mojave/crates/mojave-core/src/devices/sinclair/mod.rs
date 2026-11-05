//! Sinclair family. The keyboard matrix and the cassette latch start here.

mod bridge;
mod keyboard;

pub use crate::Cassette;
pub use bridge::Bridge;
pub use keyboard::KeyMatrix;
