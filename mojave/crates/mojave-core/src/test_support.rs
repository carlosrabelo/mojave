//! Helpers for tests. Release builds omit this module.
//!
//! The helpers load a byte slice, build a machine from owned devices, and
//! compare a register snapshot. They do not know any preset id.

use crate::{Cpu, Device, Machine, Memory, Overlap, Register};

impl Device for Box<dyn Device> {
    fn read(&mut self, address: u16) -> u8 {
        (**self).read(address)
    }

    fn fetch(&mut self, address: u16) -> u8 {
        (**self).fetch(address)
    }

    fn write(&mut self, address: u16, value: u8) {
        (**self).write(address, value)
    }

    fn load(&mut self, offset: u16, bytes: &[u8]) {
        (**self).load(offset, bytes);
    }

    fn reset(&mut self) {
        (**self).reset();
    }

    fn tick(&mut self, cycles: u32) {
        (**self).tick(cycles);
    }

    fn direct_pointer(&mut self, offset: usize) -> *mut u8 {
        (**self).direct_pointer(offset)
    }

    fn is_read_only(&self) -> bool {
        (**self).is_read_only()
    }

    fn irq(&self) -> bool {
        (**self).irq()
    }

    fn nmi(&self) -> bool {
        (**self).nmi()
    }
}

/// Install `bytes` at `offset`, using [`Memory::load`].
///
/// The read-only flag does not block this helper. Bytes past the end are dropped.
pub fn load_byte_slice(memory: &mut Memory, offset: usize, bytes: &[u8]) {
    memory.load(offset, bytes);
}

/// Build a machine that owns `mapped` devices and then `unmapped` ones.
///
/// Mapped devices are attached in order. An overlap returns [`Overlap`] and
/// drops the machine. Unmapped devices join the tick list with no memory map.
pub fn machine_from_devices<C: Cpu>(
    cpu: C,
    mapped: Vec<(u16, u16, Box<dyn Device>)>,
    unmapped: Vec<Box<dyn Device>>,
) -> Result<Machine<C>, Overlap> {
    let mut machine = Machine::new(cpu);
    for (start, end_exclusive, device) in mapped {
        machine.attach_device(start, end_exclusive, device)?;
    }
    for device in unmapped {
        machine.add_owned_device(device);
    }
    Ok(machine)
}

/// True when the two snapshots have the same names and values, in order.
pub fn registers_match(actual: &[Register], expected: &[Register]) -> bool {
    actual == expected
}

/// Fail the test when the snapshots differ.
pub fn assert_registers(actual: &[Register], expected: &[Register]) {
    assert!(
        registers_match(actual, expected),
        "register snapshot mismatch: {actual:?} != {expected:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::{assert_registers, load_byte_slice, machine_from_devices, registers_match};
    use crate::{Cpu, Device, Memory, Register, SharedBus};

    struct Idle {
        bus: Option<SharedBus>,
        pc: u16,
    }

    impl Cpu for Idle {
        fn step(&mut self) -> u32 {
            1
        }

        fn registers(&self) -> Vec<Register> {
            vec![Register {
                name: "PC",
                value: self.pc,
            }]
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Cell {
        value: u8,
    }

    impl Device for Cell {
        fn read(&mut self, _address: u16) -> u8 {
            self.value
        }

        fn write(&mut self, _address: u16, value: u8) {
            self.value = value;
        }
    }

    #[test]
    fn load_byte_slice_installs_bytes_past_the_read_only_flag() {
        let mut memory = Memory::new(4, true);
        load_byte_slice(&mut memory, 1, &[0x10, 0x20, 0x30, 0x40]);
        assert_eq!(memory.read(0), 0);
        assert_eq!(memory.read(1), 0x10);
        assert_eq!(memory.read(2), 0x20);
        assert_eq!(memory.read(3), 0x30);
    }

    #[test]
    fn machine_from_devices_maps_the_range_and_leaves_the_next_byte_unmapped() {
        let mut machine = machine_from_devices(
            Idle {
                bus: None,
                pc: 0x0100,
            },
            vec![(0x4000, 0x4001, Box::new(Cell { value: 0 }))],
            vec![Box::new(Cell { value: 0 })],
        )
        .unwrap();
        machine.bus().borrow_mut().write(0x4000, 0x3C);
        assert_eq!(machine.bus().borrow_mut().read(0x4000), 0x3C);
        assert_eq!(machine.bus().borrow_mut().read(0x4001), 0xFF);
        assert_eq!(machine.step(), 1);
        assert_registers(
            &machine.cpu().registers(),
            &[Register {
                name: "PC",
                value: 0x0100,
            }],
        );
    }

    #[test]
    fn an_overlapping_map_returns_overlap() {
        let built = machine_from_devices(
            Idle { bus: None, pc: 0 },
            vec![
                (0x0000, 0x0010, Box::new(Memory::new(0x10, false))),
                (0x0008, 0x0020, Box::new(Memory::new(0x18, false))),
            ],
            Vec::new(),
        );
        assert!(built.is_err());
    }

    #[test]
    fn register_snapshots_match_in_order() {
        let snapshot = [Register {
            name: "PC",
            value: 1,
        }];
        let swapped = [Register {
            name: "PC",
            value: 2,
        }];
        assert!(registers_match(&snapshot, &snapshot));
        assert!(!registers_match(&snapshot, &swapped));
    }

    #[test]
    #[should_panic(expected = "register snapshot mismatch")]
    fn assert_registers_rejects_a_different_snapshot() {
        assert_registers(
            &[Register {
                name: "PC",
                value: 1,
            }],
            &[Register {
                name: "PC",
                value: 2,
            }],
        );
    }
}
