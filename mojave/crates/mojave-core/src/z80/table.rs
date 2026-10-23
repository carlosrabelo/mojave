//! One handler for every primary opcode byte.
use super::Z80;
use super::prefix::{cb, dd, ed, fd};
use super::primary::{
    alu_a, alu_immediate, control, di, ei, ex_de_hl, ex_sp_hl, exx, halt, in_a_n, is_control,
    ld_r_r, ld_sp_hl, loads_and_pairs, nop, out_n_a, primary_stub,
};

pub(crate) type Handler = fn(&mut Z80) -> u32;

const fn table() -> [Handler; 256] {
    let mut handlers = [primary_stub as Handler; 256];
    handlers[0x00] = nop;
    handlers[0x76] = halt;
    let mut opcode = 1u8;
    while opcode < 0x40 {
        let branch = opcode == 0x10
            || opcode == 0x18
            || opcode == 0x20
            || opcode == 0x28
            || opcode == 0x30
            || opcode == 0x38;
        if !branch {
            handlers[opcode as usize] = loads_and_pairs;
        }
        opcode += 1;
    }
    opcode = 0x40;
    while opcode < 0x80 {
        if opcode != 0x76 {
            handlers[opcode as usize] = ld_r_r;
        }
        opcode += 1;
    }
    opcode = 0x80;
    while opcode < 0xC0 {
        handlers[opcode as usize] = alu_a;
        opcode += 1;
    }
    let mut slot = 0u16;
    while slot < 256 {
        if is_control(slot as u8) {
            handlers[slot as usize] = control;
        }
        slot += 1;
    }
    handlers[0xC6] = alu_immediate;
    handlers[0xCE] = alu_immediate;
    handlers[0xD3] = out_n_a;
    handlers[0xD6] = alu_immediate;
    handlers[0xD9] = exx;
    handlers[0xDB] = in_a_n;
    handlers[0xDE] = alu_immediate;
    handlers[0xE3] = ex_sp_hl;
    handlers[0xE6] = alu_immediate;
    handlers[0xEB] = ex_de_hl;
    handlers[0xEE] = alu_immediate;
    handlers[0xF6] = alu_immediate;
    handlers[0xF9] = ld_sp_hl;
    handlers[0xFE] = alu_immediate;
    handlers[0xCB] = cb;
    handlers[0xDD] = dd;
    handlers[0xED] = ed;
    handlers[0xF3] = di;
    handlers[0xFB] = ei;
    handlers[0xFD] = fd;
    handlers
}

pub(crate) static PRIMARY: [Handler; 256] = table();
