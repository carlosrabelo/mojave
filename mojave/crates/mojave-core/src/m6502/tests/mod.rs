use super::{AddressMode, M6502};
use crate::{Bus, Cpu, Device, Memory};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(super) struct Flat {
    pub(super) data: Vec<u8>,
    pub(super) reads: Rc<Cell<u32>>,
    pub(super) writes: Rc<Cell<u32>>,
    pub(super) read_only: bool,
}

impl Flat {
    pub(super) fn new(size: usize, read_only: bool) -> Self {
        Self {
            data: vec![0; size],
            reads: Rc::new(Cell::new(0)),
            writes: Rc::new(Cell::new(0)),
            read_only,
        }
    }
}

impl Device for Flat {
    fn read(&mut self, address: u16) -> u8 {
        self.reads.set(self.reads.get() + 1);
        self.data.get(usize::from(address)).copied().unwrap_or(0)
    }

    fn write(&mut self, address: u16, value: u8) {
        self.writes.set(self.writes.get() + 1);
        if self.read_only {
            return;
        }
        if let Some(slot) = self.data.get_mut(usize::from(address)) {
            *slot = value;
        }
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        if offset < self.data.len() {
            self.data.as_mut_ptr().wrapping_add(offset)
        } else {
            std::ptr::null_mut()
        }
    }

    fn is_read_only(&self) -> bool {
        self.read_only
    }
}

pub(super) fn value(cpu: &M6502, name: &str) -> u16 {
    cpu.registers()
        .into_iter()
        .find(|register| register.name == name)
        .unwrap()
        .value
}

#[test]
fn reset_loads_the_vector_and_sets_p() {
    let mut memory = Memory::new(0x400, false);
    memory.load(0x3FC, &[0x34, 0x12]);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0xFC00, 0x0000, memory)
        .unwrap();
    let mut cpu = M6502::new();
    cpu.a = 0x11;
    cpu.x = 0x22;
    cpu.y = 0x33;
    cpu.sp = 0xFD;
    cpu.pc = 0x0100;
    cpu.set_bus(Rc::clone(&bus));
    cpu.reset();
    assert_eq!(value(&cpu, "A"), 0);
    assert_eq!(value(&cpu, "X"), 0);
    assert_eq!(value(&cpu, "Y"), 0);
    assert_eq!(value(&cpu, "SP"), 0);
    assert_eq!(value(&cpu, "P"), 0x24);
    assert_eq!(value(&cpu, "PC"), 0x1234);
}

#[test]
fn status_bit_5_reads_as_one() {
    let mut cpu = M6502::new();
    cpu.p = 0;
    assert_eq!(value(&cpu, "P"), 0x20);
}

#[test]
fn nop_and_the_placeholder_take_two_cycles() {
    let mut memory = Flat::new(0x400, false);
    memory.data[0] = 0xEA;
    memory.data[1] = 0x1A;
    let reads = Rc::clone(&memory.reads);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x1000, 0x1400, memory)
        .unwrap();
    let mut cpu = M6502::new();
    cpu.pc = 0x1000;
    cpu.set_bus(Rc::clone(&bus));

    assert_eq!(cpu.step(), 2);
    assert_eq!(value(&cpu, "PC"), 0x1001);
    assert_eq!(cpu.step(), 2);
    assert_eq!(value(&cpu, "PC"), 0x1002);
    assert_eq!(value(&cpu, "P"), 0x20);
    assert_eq!(reads.get(), 0);
}

#[test]
fn a_read_only_page_is_not_written_through_the_cache() {
    let mut memory = Flat::new(0x400, true);
    memory.data[0] = 0x11;
    let writes = Rc::clone(&memory.writes);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x2000, 0x2400, memory)
        .unwrap();
    let mut cpu = M6502::new();
    cpu.set_bus(Rc::clone(&bus));
    cpu.write_byte(0x2000, 0x22);
    assert_eq!(cpu.read_byte(0x2000), 0x11);
    assert_eq!(writes.get(), 1);
}

pub(super) fn ready(pc: u16, x: u8, y: u8) -> M6502 {
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0, 0, Memory::new(0x10000, false))
        .unwrap();
    let mut cpu = M6502::new();
    cpu.pc = pc;
    cpu.x = x;
    cpu.y = y;
    cpu.set_bus(bus);
    cpu
}

pub(super) fn plant(cpu: &mut M6502, address: u16, bytes: &[u8]) {
    for (index, byte) in bytes.iter().enumerate() {
        cpu.write_byte(address.wrapping_add(index as u16), *byte);
    }
}

#[test]
fn implied_accumulator_and_immediate_consume_only_their_operand() {
    let mut cpu = ready(0x1000, 0, 0);
    plant(&mut cpu, 0x1000, &[0xAB]);
    let implied = cpu.operand(AddressMode::Implied, false);
    assert_eq!(implied.address, 0);
    assert_eq!(implied.extra, 0);
    assert_eq!(cpu.pc, 0x1000);
    let accumulator = cpu.operand(AddressMode::Accumulator, false);
    assert_eq!(accumulator.extra, 0);
    assert_eq!(cpu.pc, 0x1000);
    let immediate = cpu.operand(AddressMode::Immediate, false);
    assert_eq!(immediate.address, 0x00AB);
    assert_eq!(immediate.extra, 0);
    assert_eq!(cpu.pc, 0x1001);
}

#[test]
fn zero_page_and_absolute_modes_form_the_named_address() {
    let mut cpu = ready(0x1000, 0x02, 0x03);
    plant(&mut cpu, 0x1000, &[0xFE, 0x34, 0x12, 0x10, 0x20]);
    assert_eq!(cpu.operand(AddressMode::ZeroPage, false).address, 0x00FE);
    assert_eq!(cpu.operand(AddressMode::Absolute, false).address, 0x1234);
    cpu.pc = 0x1003;
    assert_eq!(cpu.operand(AddressMode::ZeroPageX, false).address, 0x0012);
    cpu.pc = 0x1003;
    assert_eq!(cpu.operand(AddressMode::ZeroPageY, false).address, 0x0013);
    cpu.pc = 0x1000;
    assert_eq!(cpu.operand(AddressMode::ZeroPageX, false).address, 0x0000);
}

#[test]
fn a_zero_page_word_wraps_inside_page_zero() {
    let mut cpu = ready(0x1000, 0x01, 0x00);
    plant(&mut cpu, 0x0000, &[0x12]);
    plant(&mut cpu, 0x00FF, &[0x34]);
    plant(&mut cpu, 0x0100, &[0x99]);
    plant(&mut cpu, 0x1000, &[0xFE, 0xFF]);
    assert_eq!(
        cpu.operand(AddressMode::IndexedIndirect, false).address,
        0x1234
    );
    cpu.pc = 0x1001;
    cpu.x = 0;
    assert_eq!(
        cpu.operand(AddressMode::IndirectIndexed, false).address,
        0x1234
    );
    assert_eq!(cpu.pc, 0x1002);
}

#[test]
fn jmp_indirect_reads_the_high_byte_from_the_same_page() {
    let mut cpu = ready(0x1000, 0, 0);
    plant(&mut cpu, 0x0200, &[0x12]);
    plant(&mut cpu, 0x0201, &[0x56]);
    plant(&mut cpu, 0x02FF, &[0x34]);
    plant(&mut cpu, 0x0300, &[0x99]);
    plant(&mut cpu, 0x1000, &[0xFF, 0x02, 0x00, 0x02]);
    let wrapped = cpu.operand(AddressMode::Indirect, false);
    assert_eq!(wrapped.address, 0x1234);
    assert_eq!(wrapped.extra, 0);
    assert_eq!(cpu.pc, 0x1002);
    let linear = cpu.operand(AddressMode::Indirect, false);
    assert_eq!(linear.address, 0x5612);
    assert_eq!(cpu.pc, 0x1004);
}

#[test]
fn indexed_addresses_add_a_cycle_only_when_the_page_changes() {
    let mut cpu = ready(0x1000, 0x01, 0x02);
    plant(&mut cpu, 0x0010, &[0xFF, 0x20]);
    plant(&mut cpu, 0x1000, &[0xFF, 0x20, 0x00, 0x20, 0x10]);
    let crossed = cpu.operand(AddressMode::AbsoluteX, false);
    assert_eq!(crossed.address, 0x2100);
    assert_eq!(crossed.extra, 1);
    let same_page = cpu.operand(AddressMode::AbsoluteY, false);
    assert_eq!(same_page.address, 0x2002);
    assert_eq!(same_page.extra, 0);
    cpu.pc = 0x1000;
    let store = cpu.operand(AddressMode::AbsoluteX, true);
    assert_eq!(store.address, 0x2100);
    assert_eq!(store.extra, 0);
    cpu.pc = 0x1004;
    let indirect = cpu.operand(AddressMode::IndirectIndexed, false);
    assert_eq!(indirect.address, 0x2101);
    assert_eq!(indirect.extra, 1);
    cpu.pc = 0x1004;
    let indirect_store = cpu.operand(AddressMode::IndirectIndexed, true);
    assert_eq!(indirect_store.address, 0x2101);
    assert_eq!(indirect_store.extra, 0);
}

#[test]
fn a_relative_operand_is_signed_from_the_next_instruction() {
    let mut cpu = ready(0x1000, 0, 0);
    plant(&mut cpu, 0x1000, &[0xFE, 0x02]);
    assert_eq!(cpu.operand(AddressMode::Relative, false).address, 0x0FFF);
    assert_eq!(cpu.pc, 0x1001);
    let forward = cpu.operand(AddressMode::Relative, false);
    assert_eq!(forward.address, 0x1004);
    assert_eq!(forward.extra, 0);
}

#[test]
fn every_official_opcode_is_bound_to_a_handler() {
    use super::alu::{alu, compare};
    use super::official::{
        bit, branch, flag, inc_dec, jump, load, nop, shift, stack, store, transfer,
    };
    use super::table::{
        ALU, ANCS, BITS, BRANCHES, COMPARES, DCPS, FLAGS, HIGHS, Handler, INC_DECS, ISCS, JUMPS,
        KILS, LAXS, LOADS, NOPS, RLAS, RRAS, SAXS, SHIFTS, SLOS, SRES, STACKS, STORES, TABLE,
        TRANSFERS, UNSTABLES,
    };
    use super::unofficial::{
        alr, anc, arr, axs, high_store, kil, las, lax, rmw_alu, sax, unofficial_nop, unstable,
    };
    use super::{brk, rti};

    use std::ptr::fn_addr_eq;

    const OFFICIAL: [u8; 151] = [
        0x00, 0x01, 0x05, 0x06, 0x08, 0x09, 0x0A, 0x0D, 0x0E, 0x10, 0x11, 0x15, 0x16, 0x18, 0x19,
        0x1D, 0x1E, 0x20, 0x21, 0x24, 0x25, 0x26, 0x28, 0x29, 0x2A, 0x2C, 0x2D, 0x2E, 0x30, 0x31,
        0x35, 0x36, 0x38, 0x39, 0x3D, 0x3E, 0x40, 0x41, 0x45, 0x46, 0x48, 0x49, 0x4A, 0x4C, 0x4D,
        0x4E, 0x50, 0x51, 0x55, 0x56, 0x58, 0x59, 0x5D, 0x5E, 0x60, 0x61, 0x65, 0x66, 0x68, 0x69,
        0x6A, 0x6C, 0x6D, 0x6E, 0x70, 0x71, 0x75, 0x76, 0x78, 0x79, 0x7D, 0x7E, 0x81, 0x84, 0x85,
        0x86, 0x88, 0x8A, 0x8C, 0x8D, 0x8E, 0x90, 0x91, 0x94, 0x95, 0x96, 0x98, 0x99, 0x9A, 0x9D,
        0xA0, 0xA1, 0xA2, 0xA4, 0xA5, 0xA6, 0xA8, 0xA9, 0xAA, 0xAC, 0xAD, 0xAE, 0xB0, 0xB1, 0xB4,
        0xB5, 0xB6, 0xB8, 0xB9, 0xBA, 0xBC, 0xBD, 0xBE, 0xC0, 0xC1, 0xC4, 0xC5, 0xC6, 0xC8, 0xC9,
        0xCA, 0xCC, 0xCD, 0xCE, 0xD0, 0xD1, 0xD5, 0xD6, 0xD8, 0xD9, 0xDD, 0xDE, 0xE0, 0xE1, 0xE4,
        0xE5, 0xE6, 0xE8, 0xE9, 0xEA, 0xEC, 0xED, 0xEE, 0xF0, 0xF1, 0xF5, 0xF6, 0xF8, 0xF9, 0xFD,
        0xFE,
    ];

    let mut claimed = [false; 256];
    let mut official = Vec::new();
    {
        let mut claim = |opcodes: &[u8], handler: Handler| {
            for opcode in opcodes {
                assert!(!claimed[usize::from(*opcode)], "duplicate {opcode:#04x}");
                claimed[usize::from(*opcode)] = true;
                official.push(*opcode);
                assert!(
                    fn_addr_eq(TABLE[usize::from(*opcode)], handler),
                    "{opcode:#04x}"
                );
            }
        };
        claim(&LOADS, load);
        claim(&STORES, store);
        claim(&TRANSFERS, transfer);
        let official_alu: Vec<u8> = ALU
            .iter()
            .copied()
            .filter(|opcode| *opcode != 0xEB)
            .collect();
        claim(&official_alu, alu);
        claim(&COMPARES, compare);
        claim(&BITS, bit);
        claim(&INC_DECS, inc_dec);
        claim(&SHIFTS, shift);
        claim(&JUMPS, jump);
        claim(&BRANCHES, branch);
        claim(&[0x00], brk);
        claim(&FLAGS, flag);
        claim(&STACKS, stack);
        claim(&[0x40], rti);
        claim(&[0xEA], nop);
    }
    official.sort_unstable();
    assert_eq!(official, OFFICIAL);

    let mut claim = |opcodes: &[u8], handler: Handler| {
        for opcode in opcodes {
            assert!(!claimed[usize::from(*opcode)], "duplicate {opcode:#04x}");
            claimed[usize::from(*opcode)] = true;
            assert!(
                fn_addr_eq(TABLE[usize::from(*opcode)], handler),
                "{opcode:#04x}"
            );
        }
    };
    claim(&[0xEB], alu);
    claim(&NOPS, unofficial_nop);
    claim(&KILS, kil);
    claim(&LAXS, lax);
    claim(&SAXS, sax);
    claim(&SLOS, rmw_alu);
    claim(&RLAS, rmw_alu);
    claim(&SRES, rmw_alu);
    claim(&RRAS, rmw_alu);
    claim(&DCPS, rmw_alu);
    claim(&ISCS, rmw_alu);
    claim(&ANCS, anc);
    claim(&[0x4B], alr);
    claim(&[0x6B], arr);
    claim(&[0xCB], axs);
    claim(&[0xBB], las);
    claim(&HIGHS, high_store);
    claim(&UNSTABLES, unstable);

    for opcode in 0u16..=255 {
        assert!(claimed[usize::from(opcode)], "{opcode:#04x}");
    }

    let mut cpu = ready(0x0200, 0, 0);
    plant(&mut cpu, 0x0200, &[0xEA, 0x1A]);
    assert_eq!(cpu.step(), 2);
    assert_eq!(cpu.pc, 0x0201);
    assert_eq!(cpu.step(), 2);
    assert_eq!(cpu.pc, 0x0202);
}

pub(super) fn run(
    bytes: &[u8],
    x: u8,
    y: u8,
    a: u8,
    sp: u8,
    p: u8,
    patches: &[(u16, u8)],
) -> (M6502, u32) {
    let mut cpu = ready(0x1000, x, y);
    cpu.a = a;
    cpu.sp = sp;
    cpu.p = p;
    plant(&mut cpu, 0x1000, bytes);
    for (address, byte) in patches {
        cpu.write_byte(*address, *byte);
    }
    let cycles = cpu.step();
    (cpu, cycles)
}

pub(super) fn flags_of(value: u8) -> u16 {
    let mut flags = 0x41u8;
    if value == 0 {
        flags |= 0x02;
    }
    if value & 0x80 != 0 {
        flags |= 0x80;
    }
    u16::from(flags | 0x20)
}

mod alu;
mod official;
mod unofficial;
