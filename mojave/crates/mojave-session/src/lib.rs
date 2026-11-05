//! Registry, loader, clock, and frame runner.
//!
//! Every frontend depends on this crate. The guest core does not.

mod clock;
mod config;
mod frame;
mod host;
mod load;
mod media;
mod presets;
mod registry;
mod session;

pub use clock::{Clock, DEFAULT_FRAME_HZ};
pub use config::Roms;
pub use frame::step_for_frame;
pub use host::{install_host_signals, take_host_break, take_host_quit};
pub use load::{
    LoadAt, LoadBin, LoadError, apply_load_bins, apply_load_bins_for, apply_load_bins_with,
    parse_load_bin, resolve_load_at,
};
pub use media::{
    Media, MediaApi, MediaError, SlotDesc, SlotKind, SlotState, cartridge_slot, slots_for,
};
pub use registry::{AddressRange, Contract, Registry};
pub use session::{Loads, SessionError, run_loaded, run_until_halt};
