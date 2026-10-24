//! Sinclair family. The keyboard matrix, the cassette latch, and the host-typing helper start here.

mod bridge;
mod cassette;
mod keyboard;
mod typing;

pub use bridge::Bridge;
pub use cassette::Cassette;
pub use keyboard::KeyMatrix;
