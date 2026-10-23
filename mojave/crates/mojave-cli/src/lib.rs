//! Headless loader and session.
//!
//! This crate reads host files. The guest core does not.

mod load;

pub use load::{LoadBin, LoadError, apply_load_bins, parse_load_bin};
