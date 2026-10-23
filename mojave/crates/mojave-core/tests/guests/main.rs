//! Guest-program harness.
//!
//! This target is built with the `test-support` feature. `guest_` tests
//! assemble the `.asm` under `tests/guests/` and load those bytes.

use std::path::{Path, PathBuf};
use std::process::Command;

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

fn guest_fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/guests")
        .join(relative)
}

/// Assemble `asm` with `z80asm`. The `.bin` is not stored in the tree.
fn assemble_z80(asm: &Path) -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("mojave-z80asm-{}", std::process::id()));
    let output = dir.join("out.bin");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let assembled = match Command::new("z80asm")
        .arg("-o")
        .arg(&output)
        .arg(asm)
        .output()
    {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            panic!("z80asm is not installed");
        }
        Err(error) => panic!("failed to run z80asm: {error}"),
        Ok(assembled) => assembled,
    };
    assert!(
        assembled.status.success(),
        "z80asm failed: {}",
        String::from_utf8_lossy(&assembled.stderr)
    );
    std::fs::read(&output).expect("assembled bin")
}

#[test]
fn guest_z80_nop_bin_matches_the_source() {
    let bytes = assemble_z80(&guest_fixture("z80/nop.asm"));
    assert_eq!(bytes, [0x00]);
    let mut memory = mojave_core::Memory::new(1, true);
    load_byte_slice(&mut memory, 0, &bytes);
    assert_eq!(memory.read(0), 0x00);
}
