//! Builtin machines. Each preset is one registry contract.

mod c64;
mod m6502;
mod m6507;
mod msx1;
mod nes;
mod sms;
mod trs80m1l1;
mod trs80m1l2;
mod trs80m3;
mod z80;
mod zx80;
mod zx81;
mod zxspectrum;

pub(crate) use c64::contract as c64;
pub(crate) use m6502::contract as m6502;
pub(crate) use m6507::contract as m6507;
pub(crate) use msx1::contract as msx1;
pub(crate) use nes::contract as nes;
pub(crate) use sms::contract as sms;
pub(crate) use trs80m1l1::contract as trs80m1l1;
pub(crate) use trs80m1l2::contract as trs80m1l2;
pub(crate) use trs80m3::contract as trs80m3;
pub(crate) use z80::contract as z80;
pub(crate) use zx80::contract as zx80;
pub(crate) use zx81::contract as zx81;
pub(crate) use zxspectrum::contract as zxspectrum;
