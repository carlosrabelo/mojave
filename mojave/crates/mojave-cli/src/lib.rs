//! Headless frontend.
//!
//! This binary parses arguments and calls `mojave-session`. It does not open a window.

mod args;

pub use args::run;
