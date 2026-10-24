//! Ports `0xE0`–`0xEF`. Interrupt mask, NMI enables, hardware control, and the RS-232 stub.

use std::cell::RefCell;
use std::rc::Rc;

use crate::{Device, PortDevice};

const RTC_MASK: u8 = 0x04;
const NMI_INTRQ: u8 = 0x80;
const RTC_PERIOD: u64 = 2_027_520 / 30;

struct Latch {
    irq_mask: u8,
    irq_status: u8,
    nmi_enable: u8,
    control: u8,
    rtc_cycles: u64,
    index: bool,
    modem_status: u8,
    baud: u8,
    uart_control: u8,
    tx: u8,
    rx: u8,
}

impl Latch {
    fn idle() -> Self {
        Self {
            irq_mask: 0,
            irq_status: 0,
            nmi_enable: 0,
            control: 0,
            rtc_cycles: 0,
            index: false,
            modem_status: 0xFF,
            baud: 0,
            uart_control: 0,
            tx: 0,
            rx: 0,
        }
    }

    fn serial_idle(&mut self) {
        self.modem_status = 0xFF;
        self.baud = 0;
        self.uart_control = 0;
        self.tx = 0;
        self.rx = 0;
    }
}

/// Low-byte decode of `0xE0`–`0xEF`. Mask bit 2 enables the 30 Hz RTC.
///
/// Interrupt status on `0xE0`–`0xE3` is active low: a 0 bit is asserted.
#[derive(Clone)]
pub struct Ports {
    latch: Rc<RefCell<Latch>>,
}

impl Ports {
    /// Mask and control clear. NMI status bits read as 1. RS-232 modem status is `0xFF`.
    pub fn new() -> Self {
        Self {
            latch: Rc::new(RefCell::new(Latch::idle())),
        }
    }

    /// Last interrupt mask write. Bit 2 enables the 30 Hz RTC.
    pub fn irq_mask(&self) -> u8 {
        self.latch.borrow().irq_mask
    }

    /// Last NMI-enable write. Bit 6 is disk DRQ, bit 7 is disk INTRQ.
    pub fn nmi_enable(&self) -> u8 {
        self.latch.borrow().nmi_enable
    }

    /// Last hardware-control write to port `0xEC`.
    pub fn control(&self) -> u8 {
        self.latch.borrow().control
    }

    /// Last baud-rate write to port `0xE9`.
    pub fn baud(&self) -> u8 {
        self.latch.borrow().baud
    }

    /// Last UART-control write to port `0xEA`.
    pub fn uart_control(&self) -> u8 {
        self.latch.borrow().uart_control
    }

    /// Last TX write to port `0xEB`. It does not become RX.
    pub fn tx(&self) -> u8 {
        self.latch.borrow().tx
    }

    /// Last RX byte. Zero after reset and after a master-reset write to `0xE8`.
    pub fn rx(&self) -> u8 {
        self.latch.borrow().rx
    }

    /// True when mask bit 2 is set.
    pub fn rtc_enabled(&self) -> bool {
        self.latch.borrow().irq_mask & RTC_MASK != 0
    }

    /// Assert or release the disk-index pulse. INTRQ is active low on a status read.
    pub fn set_index(&self, asserted: bool) {
        self.latch.borrow_mut().index = asserted;
    }
}

impl Default for Ports {
    fn default() -> Self {
        Self::new()
    }
}

impl PortDevice for Ports {
    fn read_port(&mut self, address: u16) -> u8 {
        let mut latch = self.latch.borrow_mut();
        match address {
            0x00..=0x03 => !latch.irq_status,
            0x04..=0x07 => {
                if latch.index {
                    !NMI_INTRQ
                } else {
                    0xFF
                }
            }
            0x08 => latch.modem_status,
            0x0A => latch.uart_control,
            0x0B => latch.rx,
            0x0C => {
                latch.irq_status &= !RTC_MASK;
                0xFF
            }
            _ => 0xFF,
        }
    }

    fn write_port(&mut self, address: u16, value: u8) {
        let mut latch = self.latch.borrow_mut();
        match address {
            0x00..=0x03 => {
                latch.irq_mask = value;
                if value & RTC_MASK == 0 {
                    latch.irq_status &= !RTC_MASK;
                }
            }
            0x04..=0x07 => latch.nmi_enable = value,
            0x08 => latch.serial_idle(),
            0x09 => latch.baud = value,
            0x0A => latch.uart_control = value,
            0x0B => latch.tx = value,
            0x0C => latch.control = value,
            _ => {}
        }
    }
}

impl Device for Ports {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        *self.latch.borrow_mut() = Latch::idle();
    }

    fn tick(&mut self, cycles: u32) {
        let mut latch = self.latch.borrow_mut();
        if latch.irq_mask & RTC_MASK == 0 {
            latch.rtc_cycles = 0;
            return;
        }
        latch.rtc_cycles = latch.rtc_cycles.saturating_add(u64::from(cycles));
        if latch.rtc_cycles >= RTC_PERIOD {
            latch.irq_status |= RTC_MASK;
            latch.rtc_cycles %= RTC_PERIOD;
        }
    }

    fn irq(&self) -> bool {
        self.latch.borrow().irq_status & RTC_MASK != 0
    }

    fn nmi(&self) -> bool {
        let latch = self.latch.borrow();
        latch.index && latch.nmi_enable & NMI_INTRQ != 0
    }
}

#[cfg(test)]
mod tests {
    use crate::{Bus, Device, PortDevice};

    use super::Ports;

    #[test]
    fn mask_and_nmi_and_control_store_without_raising_a_line() {
        let mut ports = Ports::new();
        assert_eq!(ports.read_port(0), 0xFF);
        assert!(!ports.rtc_enabled());
        ports.write_port(0, 0x04);
        assert_eq!(ports.irq_mask(), 0x04);
        assert!(ports.rtc_enabled());
        assert_eq!(ports.read_port(0), 0xFF);
        assert_eq!(ports.read_port(2), 0xFF);
        ports.write_port(4, 0xC0);
        assert_eq!(ports.nmi_enable(), 0xC0);
        assert_eq!(ports.read_port(4), 0xFF);
        assert_eq!(ports.read_port(7), 0xFF);
        ports.write_port(0x0C, 0x0C);
        assert_eq!(ports.control(), 0x0C);
        assert_eq!(ports.read_port(0x0C), 0xFF);
        Device::reset(&mut ports);
        assert_eq!(ports.irq_mask(), 0);
        assert_eq!(ports.nmi_enable(), 0);
        assert_eq!(ports.control(), 0);
        assert_eq!(ports.read_port(0), 0xFF);
    }

    #[test]
    fn a_low_byte_alias_reaches_the_mask() {
        let ports = Ports::new();
        let mut bus = Bus::new();
        bus.attach_port(0x00E0, 0x00F0, true, ports.clone())
            .unwrap();
        bus.write_port(0x01E0, 0x04);
        assert_eq!(ports.irq_mask(), 0x04);
        assert_eq!(bus.read_port(0x00E0), 0xFF);
        assert_eq!(bus.read_port(0x01EC), 0xFF);
        bus.write_port(0x00F0, 0x22);
        assert_eq!(bus.read_port(0x00F0), 0xFF);
    }

    #[test]
    fn thirty_hz_raises_irq_only_while_the_mask_bit_is_set() {
        let mut ports = Ports::new();
        let period = u32::try_from(super::RTC_PERIOD).unwrap();
        ports.tick(period);
        assert!(!ports.irq());
        ports.write_port(0, 0x04);
        ports.tick(period - 1);
        assert!(!ports.irq());
        ports.tick(1);
        assert!(ports.irq());
        assert_eq!(ports.read_port(0), 0xFB);
        assert_eq!(ports.read_port(0x0C), 0xFF);
        assert!(!ports.irq());
        ports.tick(period);
        assert!(ports.irq());
        ports.write_port(0, 0);
        assert!(!ports.irq());
    }

    #[test]
    fn rs232_stores_and_master_reset_restores_idle() {
        let mut ports = Ports::new();
        assert_eq!(ports.read_port(0x08), 0xFF);
        assert_eq!(ports.read_port(0x09), 0xFF);
        assert_eq!(ports.read_port(0x0A), 0);
        assert_eq!(ports.read_port(0x0B), 0);
        ports.write_port(0x09, 0x55);
        assert_eq!(ports.baud(), 0x55);
        assert_eq!(ports.read_port(0x09), 0xFF);
        ports.write_port(0x0A, 0x2A);
        assert_eq!(ports.uart_control(), 0x2A);
        assert_eq!(ports.read_port(0x0A), 0x2A);
        ports.write_port(0x0B, 0x41);
        assert_eq!(ports.tx(), 0x41);
        assert_eq!(ports.rx(), 0);
        assert_eq!(ports.read_port(0x0B), 0);
        ports.write_port(0, 0x04);
        ports.write_port(4, 0x80);
        ports.write_port(0x0C, 0x0C);
        ports.write_port(0x08, 0x01);
        assert_eq!(ports.read_port(0x08), 0xFF);
        assert_eq!(ports.baud(), 0);
        assert_eq!(ports.uart_control(), 0);
        assert_eq!(ports.tx(), 0);
        assert_eq!(ports.rx(), 0);
        assert_eq!(ports.read_port(0x0A), 0);
        assert_eq!(ports.read_port(0x0B), 0);
        assert_eq!(ports.irq_mask(), 0x04);
        assert_eq!(ports.nmi_enable(), 0x80);
        assert_eq!(ports.control(), 0x0C);
        Device::reset(&mut ports);
        assert_eq!(ports.read_port(0x08), 0xFF);
        assert_eq!(ports.read_port(0x0B), 0);
        assert_eq!(ports.irq_mask(), 0);
    }
}
