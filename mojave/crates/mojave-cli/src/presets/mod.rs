//! Builtin machines. Each preset is one registry contract.

mod m6502;
mod z80;

pub(crate) use m6502::contract as m6502;
pub(crate) use z80::contract as z80;
