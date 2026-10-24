//! Sinclair family. The keyboard matrix, the cassette latch, and the host bridge start here.

mod bridge;
mod cassette;
mod keyboard;

pub use bridge::Bridge;
pub use cassette::Cassette;
pub use keyboard::KeyMatrix;
