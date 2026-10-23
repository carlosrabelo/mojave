//! Headless loader and session.
//!
//! This crate reads host files. The guest core does not.

mod config;
mod load;
mod session;

pub use config::Roms;
pub use load::{LoadBin, LoadError, apply_load_bins, apply_load_bins_with, parse_load_bin};
pub use session::run_until_halt;
