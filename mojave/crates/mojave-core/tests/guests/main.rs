//! Guest-program harness. Fixture tests arrive with the nop image.
//!
//! This target is built with the `test-support` feature.

use mojave_core::test_support::{assert_registers, load_byte_slice, machine_from_devices};
use mojave_core::{Cpu, Device, Register, SharedBus};

struct Idle {
    bus: Option<SharedBus>,
}

impl Cpu for Idle {
    fn step(&mut self) -> u32 {
        1
    }

    fn registers(&self) -> Vec<Register> {
        vec![Register {
            name: "PC",
            value: 0,
        }]
    }

    fn bus_slot(&mut self) -> &mut Option<SharedBus> {
        &mut self.bus
    }
}

struct Cell;

impl Device for Cell {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}
}

#[test]
fn harness_links_test_support() {
    let mut memory = mojave_core::Memory::new(1, true);
    load_byte_slice(&mut memory, 0, &[0x00]);
    assert_eq!(memory.read(0), 0x00);
    let machine = machine_from_devices(Idle { bus: None }, Vec::new(), vec![Box::new(Cell)])
        .expect("empty map");
    assert_registers(
        &machine.cpu().registers(),
        &[Register {
            name: "PC",
            value: 0,
        }],
    );
}
