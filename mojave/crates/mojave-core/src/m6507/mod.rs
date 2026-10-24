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

    fn set_int(&mut self, active: bool) {
        self.set_irq(active);
    }

    fn int_line(&self) -> bool {
        self.irq
    }

    fn set_nmi(&mut self, active: bool) {
        M6507::set_nmi(self, active);
    }

    fn nmi_line(&self) -> bool {
        self.nmi
    }

    fn update_page_table(&mut self) {
        self.core.update_page_table();
    }
}

#[cfg(test)]
mod tests;
