use super::Z80;
use crate::{Bus, Cpu, Device, PortDevice};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

mod cb;
mod coverage;
mod ed;
mod index;
mod interrupts;
mod main_set;

struct Flat {
    data: Vec<u8>,
    reads: Rc<Cell<u32>>,
    writes: Rc<Cell<u32>>,
    read_only: bool,
}

impl Flat {
    fn new(size: usize, read_only: bool) -> Self {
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

struct Seen {
    data: Vec<u8>,
    reads: Rc<RefCell<Vec<u16>>>,
}

impl Device for Seen {
    fn read(&mut self, address: u16) -> u8 {
        self.reads.borrow_mut().push(address);
        self.data.get(usize::from(address)).copied().unwrap_or(0)
    }

    fn write(&mut self, _address: u16, _value: u8) {}
}

fn value(cpu: &Z80, name: &str) -> u16 {
    cpu.registers()
        .into_iter()
        .find(|register| register.name == name)
        .unwrap()
        .value
}

fn step_bytes(bytes: &[u8], prepare: impl FnOnce(&mut Z80)) -> (Z80, Rc<RefCell<Bus>>, u32) {
    let mut memory = crate::Memory::new(0x400, false);
    memory.load(0, bytes);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x0000, 0x0400, memory)
        .unwrap();
    let mut cpu = Z80::new();
    cpu.set_bus(Rc::clone(&bus));
    prepare(&mut cpu);
    let cycles = cpu.step();
    (cpu, bus, cycles)
}

type PortReads = Rc<RefCell<Vec<u16>>>;
type PortWrites = Rc<RefCell<Vec<(u16, u8)>>>;

struct LoggedPort {
    value: u8,
    reads: PortReads,
    writes: PortWrites,
}

impl PortDevice for LoggedPort {
    fn read_port(&mut self, address: u16) -> u8 {
        self.reads.borrow_mut().push(address);
        self.value
    }

    fn write_port(&mut self, address: u16, value: u8) {
        self.writes.borrow_mut().push((address, value));
    }
}

fn attach_logged_port(bus: &Rc<RefCell<Bus>>, value: u8) -> (PortReads, PortWrites) {
    let reads = Rc::new(RefCell::new(Vec::new()));
    let writes = Rc::new(RefCell::new(Vec::new()));
    bus.borrow_mut()
        .attach_port(
            0,
            0,
            false,
            LoggedPort {
                value,
                reads: Rc::clone(&reads),
                writes: Rc::clone(&writes),
            },
        )
        .unwrap();
    (reads, writes)
}
fn plant_port(cpu: &mut Z80, value: u8, reads: PortReads, writes: PortWrites) {
    cpu.bus()
        .borrow_mut()
        .attach_port(
            0,
            0,
            false,
            LoggedPort {
                value,
                reads,
                writes,
            },
        )
        .unwrap();
}

#[test]
fn reset_clears_the_register_file() {
    let mut cpu = Z80::new();
    cpu.af = 0x12B5;
    cpu.bc = 0x1111;
    cpu.pc = 0x4000;
    cpu.i = 0x3C;
    cpu.r = 0xFF;
    cpu.iff1 = true;
    cpu.iff2 = true;
    cpu.im = 2;
    cpu.halted = true;
    cpu.reset();
    assert!(!cpu.halted());
    let names: Vec<&str> = cpu
        .registers()
        .iter()
        .map(|register| register.name)
        .collect();
    assert_eq!(
        names,
        [
            "AF", "BC", "DE", "HL", "AF'", "BC'", "DE'", "HL'", "IX", "IY", "SP", "PC", "WZ", "A",
            "F", "I", "R", "S", "Z", "H", "PV", "N", "C", "IFF1", "IFF2", "IM",
        ]
    );
    assert!(cpu.registers().iter().all(|register| register.value == 0));
}

#[test]
fn the_snapshot_splits_a_and_the_flag_bits() {
    let mut cpu = Z80::new();
    cpu.af = 0x12B5;
    cpu.iff1 = true;
    cpu.im = 2;
    assert_eq!(value(&cpu, "A"), 0x12);
    assert_eq!(value(&cpu, "F"), 0xB5);
    assert_eq!(value(&cpu, "S"), 1);
    assert_eq!(value(&cpu, "Z"), 0);
    assert_eq!(value(&cpu, "H"), 1);
    assert_eq!(value(&cpu, "PV"), 1);
    assert_eq!(value(&cpu, "N"), 0);
    assert_eq!(value(&cpu, "C"), 1);
    assert_eq!(value(&cpu, "IFF1"), 1);
    assert_eq!(value(&cpu, "IFF2"), 0);
    assert_eq!(value(&cpu, "IM"), 2);
}

#[test]
fn nop_and_an_immediate_add_increment_r_through_the_cache() {
    let mut memory = Flat::new(0x400, false);
    memory.data[0] = 0x00;
    memory.data[1] = 0xC6;
    let reads = Rc::clone(&memory.reads);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x0400, 0x0800, memory)
        .unwrap();
    let mut cpu = Z80::new();
    cpu.pc = 0x0400;
    cpu.set_bus(Rc::clone(&bus));

    assert_eq!(cpu.step(), 4);
    assert_eq!(cpu.pc, 0x0401);
    assert_eq!(value(&cpu, "R"), 1);
    assert!(!cpu.halted());

    assert_eq!(cpu.step(), 7);
    assert_eq!(cpu.pc, 0x0403);
    assert_eq!(value(&cpu, "R"), 2);
    assert_eq!(reads.get(), 0);
}

#[test]
fn a_cached_write_lands_in_ram_without_calling_the_device() {
    let memory = Flat::new(0x400, false);
    let reads = Rc::clone(&memory.reads);
    let writes = Rc::clone(&memory.writes);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x0400, 0x0800, memory)
        .unwrap();
    let mut cpu = Z80::new();
    cpu.set_bus(Rc::clone(&bus));
    cpu.write_byte(0x0402, 0xAB);
    assert_eq!(cpu.read_byte(0x0402), 0xAB);
    assert_eq!(reads.get(), 0);
    assert_eq!(writes.get(), 0);
    assert_eq!(bus.borrow_mut().read(0x0402), 0xAB);
}

#[test]
fn a_read_only_page_is_not_written_through_the_cache() {
    let mut memory = Flat::new(0x400, true);
    memory.data[0] = 0x11;
    let writes = Rc::clone(&memory.writes);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(0x0800, 0x0C00, memory)
        .unwrap();
    let mut cpu = Z80::new();
    cpu.set_bus(Rc::clone(&bus));
    cpu.write_byte(0x0800, 0x22);
    assert_eq!(cpu.read_byte(0x0800), 0x11);
    assert_eq!(writes.get(), 1);
    assert_eq!(bus.borrow_mut().read(0x0800), 0x11);
}

#[test]
fn a_page_split_across_two_mappings_is_not_cached() {
    let low = Flat::new(0x200, false);
    let mut high = Flat::new(0x200, false);
    high.data[0] = 0x00;
    let reads = Rc::clone(&high.reads);
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut().attach_memory(0x0000, 0x0200, low).unwrap();
    bus.borrow_mut()
        .attach_memory(0x0200, 0x0400, high)
        .unwrap();
    let mut cpu = Z80::new();
    cpu.pc = 0x0200;
    cpu.set_bus(Rc::clone(&bus));
    assert_eq!(cpu.step(), 4);
    assert_eq!(reads.get(), 1);
}

#[test]
fn halt_fetches_the_byte_at_pc_and_leaves_pc() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let bus = Rc::new(RefCell::new(Bus::new()));
    bus.borrow_mut()
        .attach_memory(
            0x0000,
            0x0010,
            Seen {
                data: vec![0x76],
                reads: Rc::clone(&seen),
            },
        )
        .unwrap();
    let mut cpu = Z80::new();
    cpu.r = 0xFF;
    cpu.set_bus(Rc::clone(&bus));

    assert_eq!(cpu.step(), 4);
    assert!(cpu.halted());
    assert_eq!(cpu.pc, 1);
    assert_eq!(value(&cpu, "R"), 0x80);

    assert_eq!(cpu.step(), 4);
    assert_eq!(cpu.pc, 1);
    assert_eq!(value(&cpu, "R"), 0x81);
    assert_eq!(seen.borrow().as_slice(), &[0, 1]);
}

#[test]
fn a_halted_step_executes_nop_instead_of_the_next_opcode() {
    let (mut cpu, _, cycles) = step_bytes(&[0x76, 0x3C], |cpu| {
        cpu.af = 0x1000;
        cpu.r = 0xFF;
    });
    assert_eq!(cycles, 4);
    assert!(cpu.halted());
    assert_eq!(cpu.pc, 1);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(value(&cpu, "R"), 0x80);

    assert_eq!(cpu.step(), 4);
    assert!(cpu.halted());
    assert_eq!(cpu.pc, 1);
    assert_eq!(value(&cpu, "A"), 0x10);
    assert_eq!(value(&cpu, "F"), 0);
    assert_eq!(value(&cpu, "R"), 0x81);
}

#[test]
fn every_primary_opcode_is_bound_to_a_handler() {
    use super::prefix;
    use super::primary;
    use super::table::{Handler, PRIMARY};
    use std::ptr::fn_addr_eq;

    assert_eq!(PRIMARY.len(), 256);
    for opcode in 0u16..=255 {
        let handler = PRIMARY[usize::from(opcode)];
        let expected: Handler = if opcode == 0x00 {
            primary::nop
        } else if opcode == 0x76 {
            primary::halt
        } else if (0x01..0x40).contains(&opcode)
            && !matches!(opcode, 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38)
        {
            primary::loads_and_pairs
        } else if (0x40..0x80).contains(&opcode) && opcode != 0x76 {
            primary::ld_r_r
        } else if (0x80..0xC0).contains(&opcode) {
            primary::alu_a
        } else if opcode == 0xCB {
            prefix::cb
        } else if opcode == 0xDD {
            prefix::dd
        } else if opcode == 0xED {
            prefix::ed
        } else if opcode == 0xF3 {
            primary::di
        } else if opcode == 0xFB {
            primary::ei
        } else if opcode == 0xFD {
            prefix::fd
        } else if matches!(
            opcode,
            0xC6 | 0xCE | 0xD6 | 0xDE | 0xE6 | 0xEE | 0xF6 | 0xFE
        ) {
            primary::alu_immediate
        } else if opcode == 0xD3 {
            primary::out_n_a
        } else if opcode == 0xD9 {
            primary::exx
        } else if opcode == 0xDB {
            primary::in_a_n
        } else if opcode == 0xE3 {
            primary::ex_sp_hl
        } else if opcode == 0xEB {
            primary::ex_de_hl
        } else if opcode == 0xF9 {
            primary::ld_sp_hl
        } else if primary::is_control(opcode as u8) {
            primary::control
        } else {
            panic!("opcode {opcode:#04x} has no handler");
        };
        assert!(fn_addr_eq(handler, expected), "{opcode:#04x}");
        assert!(
            !fn_addr_eq(handler, primary::primary_stub as Handler),
            "{opcode:#04x}"
        );

        let single_byte = fn_addr_eq(handler, primary::nop as Handler)
            || fn_addr_eq(handler, primary::halt as Handler);
        if !single_byte {
            continue;
        }

        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x0001, Flat::new(1, false))
            .unwrap();
        bus.borrow_mut().write(0, opcode as u8);
        let mut cpu = Z80::new();
        cpu.set_bus(Rc::clone(&bus));
        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.pc, 1);
        assert_eq!(cpu.halted(), opcode == 0x76);
        assert_eq!(value(&cpu, "R"), 1);
    }
}
