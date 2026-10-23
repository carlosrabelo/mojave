//! MOS 6507. The 6502 handlers, with every bus address masked to 13 bits.
//!
//! External IRQ and NMI are stored here and ignored. They are not the 6502 lines.

use crate::m6502::M6502;
use crate::{Cpu, Register, SharedBus};

/// 6507 core. Every bus address is masked with `0x1FFF`.
pub struct M6507 {
    core: M6502,
    irq: bool,
    nmi: bool,
}

impl M6507 {
    /// 6502 register file with the 13-bit address mask.
    pub fn new() -> Self {
        Self {
            core: M6502::with_address_mask(0x1FFF),
            irq: false,
            nmi: false,
        }
    }

    /// Level of the external IRQ pin. The pin does not start an interrupt.
    pub fn set_irq(&mut self, active: bool) {
        self.irq = active;
    }

    /// Level of the external NMI pin. The pin does not start an interrupt.
    pub fn set_nmi(&mut self, active: bool) {
        self.nmi = active;
    }

    /// Read one byte. `address` is masked before it reaches the bus.
    pub fn read_byte(&mut self, address: u16) -> u8 {
        self.core.read_byte(address)
    }

    /// Write one byte. `address` is masked before it reaches the bus.
    pub fn write_byte(&mut self, address: u16, value: u8) {
        self.core.write_byte(address, value)
    }
}

impl Default for M6507 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cpu for M6507 {
    fn reset(&mut self) {
        self.core.reset();
    }

    fn step(&mut self) -> u32 {
        let _pins = (self.irq, self.nmi);
        self.core.step()
    }

    fn registers(&self) -> Vec<Register> {
        self.core.registers()
    }

    fn bus_slot(&mut self) -> &mut Option<SharedBus> {
        self.core.bus_slot()
    }

    fn update_page_table(&mut self) {
        self.core.update_page_table();
    }
}

#[cfg(test)]
mod tests {
    use super::M6507;
    use crate::{Bus, Cpu, Device, Memory};
    use std::cell::RefCell;
    use std::rc::Rc;

    struct Trace {
        data: Vec<u8>,
        reads: Rc<RefCell<Vec<u16>>>,
    }

    impl Device for Trace {
        fn read(&mut self, address: u16) -> u8 {
            self.reads.borrow_mut().push(address);
            self.data.get(usize::from(address)).copied().unwrap_or(0)
        }

        fn write(&mut self, _address: u16, _value: u8) {}
    }

    fn value(cpu: &M6507, name: &str) -> u16 {
        cpu.registers()
            .into_iter()
            .find(|register| register.name == name)
            .unwrap()
            .value
    }

    #[test]
    fn a_write_to_0x2005_lands_at_offset_0x0005() {
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, Memory::new(0x2000, false))
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.write_byte(0x2005, 0xAB);
        assert_eq!(cpu.read_byte(0x0005), 0xAB);
        assert_eq!(bus.borrow_mut().read(0x0005), 0xAB);
        assert_eq!(cpu.read_byte(0x4005), 0xAB);
    }

    #[test]
    fn a_write_through_0x3456_is_visible_at_0x1456() {
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, Memory::new(0x2000, false))
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.write_byte(0x3456, 0xAB);
        assert_eq!(cpu.read_byte(0x1456), 0xAB);
        assert_eq!(cpu.read_byte(0x5456), 0xAB);
        assert_eq!(bus.borrow_mut().read(0x1456), 0xAB);
        cpu.write_byte(0x3FFF, 0xCD);
        assert_eq!(cpu.read_byte(0x1FFF), 0xCD);
        assert_eq!(bus.borrow_mut().read(0x1FFF), 0xCD);
    }

    #[test]
    fn a_jsr_above_the_window_pushes_on_the_stack_page() {
        let mut memory = Memory::new(0x2000, false);
        memory.load(0x1FFC, &[0x00, 0x30]);
        memory.load(0x1000, &[0x20, 0x34, 0x12]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, memory)
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        assert_eq!(cpu.step(), 6);
        assert_eq!(value(&cpu, "PC"), 0x1234);
        assert_eq!(value(&cpu, "SP"), 0xFE);
        assert_eq!(cpu.read_byte(0x0100), 0x30);
        assert_eq!(cpu.read_byte(0x2100), 0x30);
        assert_eq!(cpu.read_byte(0x01FF), 0x02);
        assert_eq!(cpu.read_byte(0x21FF), 0x02);
        assert_eq!(bus.borrow_mut().read(0x0100), 0x30);
    }

    #[test]
    fn a_store_to_0x3456_lands_at_0x1456() {
        let mut memory = Memory::new(0x2000, false);
        memory.load(0x1FFC, &[0x00, 0x10]);
        memory.load(0x1000, &[0x8D, 0x56, 0x34]);
        memory.load(0x1456, &[0xFF]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, memory)
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        assert_eq!(cpu.step(), 4);
        assert_eq!(cpu.read_byte(0x1456), 0);
        assert_eq!(cpu.read_byte(0x3456), 0);
        assert_eq!(bus.borrow_mut().read(0x1456), 0);
    }

    #[test]
    fn a_fetch_at_0x2000_reads_offset_0_and_ignores_the_pins() {
        let mut data = vec![0; 0x2000];
        data[0] = 0xEA;
        data[0x1FFC] = 0x00;
        data[0x1FFD] = 0x20;
        let reads = Rc::new(RefCell::new(Vec::new()));
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(
                0x0000,
                0x2000,
                Trace {
                    data,
                    reads: Rc::clone(&reads),
                },
            )
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        reads.borrow_mut().clear();
        cpu.set_irq(true);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x2001);
        assert_eq!(reads.borrow().as_slice(), &[0x0000]);
    }

    #[test]
    fn reset_reads_the_vector_inside_the_8kib_window() {
        let mut memory = Memory::new(0x2000, false);
        memory.load(0x1FFC, &[0x34, 0x12]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, memory)
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        assert_eq!(value(&cpu, "PC"), 0x1234);
        assert_eq!(value(&cpu, "P"), 0x24);
        assert_eq!(value(&cpu, "A"), 0);
        assert_eq!(value(&cpu, "SP"), 0);
    }

    #[test]
    fn irq_and_nmi_pins_leave_the_next_instruction_running() {
        let mut memory = Memory::new(0x2000, false);
        memory.load(0x1FFC, &[0x00, 0x10]);
        memory.load(0x1000, &[0x58, 0xEA, 0xA9, 0x42]);
        memory.load(0x1FFA, &[0x00, 0x00]);
        memory.load(0x1FFE, &[0xFF, 0xFF]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, memory)
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        cpu.set_irq(true);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x1001);
        assert_eq!(value(&cpu, "P"), 0x20);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x1002);
        assert_eq!(cpu.step(), 2);
        assert_eq!(value(&cpu, "PC"), 0x1004);
        assert_eq!(value(&cpu, "A"), 0x42);
    }

    #[test]
    fn brk_reads_the_vector_at_0x1ffe() {
        let mut memory = Memory::new(0x2000, false);
        memory.load(0x1FFC, &[0x00, 0x10]);
        memory.load(0x1000, &[0x00, 0xEA]);
        memory.load(0x1FFA, &[0x00, 0x00]);
        memory.load(0x1FFE, &[0x34, 0x12]);
        let bus = Rc::new(RefCell::new(Bus::new()));
        bus.borrow_mut()
            .attach_memory(0x0000, 0x2000, memory)
            .unwrap();
        let mut cpu = M6507::new();
        cpu.set_bus(Rc::clone(&bus));
        cpu.reset();
        cpu.set_irq(true);
        cpu.set_nmi(true);
        assert_eq!(cpu.step(), 7);
        assert_eq!(value(&cpu, "PC"), 0x1234);
        assert_eq!(value(&cpu, "P"), 0x24);
        assert_eq!(value(&cpu, "SP"), 0xFD);
        assert_eq!(cpu.read_byte(0x0100), 0x10);
        assert_eq!(cpu.read_byte(0x01FF), 0x02);
        assert_eq!(cpu.read_byte(0x01FE), 0x34);
    }
}
