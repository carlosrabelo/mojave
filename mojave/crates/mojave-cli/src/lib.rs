//! Headless loader and session.
//!
//! This crate reads host files. The guest core does not.

mod args;
mod clock;
mod config;
mod frame;
mod load;
mod presets;
mod registry;
mod session;

pub use args::run;
pub use clock::{Clock, DEFAULT_FRAME_HZ};
pub use config::Roms;
pub use frame::step_for_frame;
pub use load::{
    LoadAt, LoadBin, LoadError, apply_load_bins, apply_load_bins_for, apply_load_bins_with,
    parse_load_bin, resolve_load_at,
};
pub use registry::{AddressRange, Contract, Registry};
pub use session::{Loads, SessionError, run_loaded, run_until_halt};
