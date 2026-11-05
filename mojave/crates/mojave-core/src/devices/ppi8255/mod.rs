//! Intel 8255 PPI. Mode 0 ports and direction control.

use crate::Device;

const PORT_A: usize = 0;
const PORT_B: usize = 1;
const PORT_C: usize = 2;

/// Intel 8255. Address bits 1–0 select A, B, C, or the control word.
#[derive(Clone)]
pub struct Ppi8255 {
    /// Output latches for ports A, B, and C.
    latch: [u8; 3],
    /// External levels driven into input pins.
    input: [u8; 3],
    /// Last accepted mode word (bit 7 set).
    mode: u8,
}

impl Ppi8255 {
    /// Mode 0, all ports input, latches cleared.
    pub fn new() -> Self {
        Self {
            latch: [0; 3],
            input: [0; 3],
            mode: 0x9B,
        }
    }

    /// Drive external input levels on port `0` (A), `1` (B), or `2` (C).
    pub fn set_input(&mut self, port: usize, value: u8) {
        if port < 3 {
            self.input[port] = value;
        }
    }

    /// Read port A.
    pub fn read_a(&self) -> u8 {
        self.read_port(PORT_A)
    }

    /// Read port B.
    pub fn read_b(&self) -> u8 {
        self.read_port(PORT_B)
    }

    /// Read port C.
    pub fn read_c(&self) -> u8 {
        self.read_port(PORT_C)
    }

    /// Write the port A output latch.
    pub fn write_a(&mut self, value: u8) {
        self.latch[PORT_A] = value;
    }

    /// Write the port B output latch.
    pub fn write_b(&mut self, value: u8) {
        self.latch[PORT_B] = value;
    }

    /// Write the port C output latch.
    pub fn write_c(&mut self, value: u8) {
        self.latch[PORT_C] = value;
    }

    /// Mode word (bit 7 set) or port C bit set/reset (bit 7 clear).
    pub fn write_control(&mut self, value: u8) {
        if value & 0x80 == 0 {
            let bit = (value >> 1) & 0x07;
            let mask = 1u8 << bit;
            if value & 0x01 != 0 {
                self.latch[PORT_C] |= mask;
            } else {
                self.latch[PORT_C] &= !mask;
            }
            return;
        }
        let group_a = (value >> 5) & 0x03;
        let group_b = (value >> 2) & 0x01;
        if group_a != 0 || group_b != 0 {
            return;
        }
        self.mode = value;
        self.latch = [0; 3];
    }

    /// Last accepted mode word.
    pub fn mode_word(&self) -> u8 {
        self.mode
    }

    /// Output latch for port `0` (A), `1` (B), or `2` (C).
    pub fn latch(&self, port: usize) -> u8 {
        self.latch.get(port).copied().unwrap_or(0)
    }

    /// True when port A is configured as an input.
    pub fn port_a_is_input(&self) -> bool {
        self.port_a_input()
    }

    fn port_a_input(&self) -> bool {
        self.mode & 0x10 != 0
    }

    fn port_b_input(&self) -> bool {
        self.mode & 0x02 != 0
    }

    fn port_c_high_input(&self) -> bool {
        self.mode & 0x08 != 0
    }

    fn port_c_low_input(&self) -> bool {
        self.mode & 0x01 != 0
    }

    fn direction_mask(&self, port: usize) -> u8 {
        match port {
            PORT_A => {
                if self.port_a_input() {
                    0xFF
                } else {
                    0x00
                }
            }
            PORT_B => {
                if self.port_b_input() {
                    0xFF
                } else {
                    0x00
                }
            }
            PORT_C => {
                let mut mask = 0u8;
                if self.port_c_low_input() {
                    mask |= 0x0F;
                }
                if self.port_c_high_input() {
                    mask |= 0xF0;
                }
                mask
            }
            _ => 0xFF,
        }
    }

    fn read_port(&self, port: usize) -> u8 {
        let inputs = self.direction_mask(port);
        (self.input[port] & inputs) | (self.latch[port] & !inputs)
    }
}

impl Default for Ppi8255 {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Ppi8255 {
    fn read(&mut self, address: u16) -> u8 {
        match address & 3 {
            0 => self.read_a(),
            1 => self.read_b(),
            2 => self.read_c(),
            _ => self.mode,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & 3 {
            0 => self.write_a(value),
            1 => self.write_b(value),
            2 => self.write_c(value),
            _ => self.write_control(value),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn tick(&mut self, _cycles: u32) {}
}

#[cfg(test)]
mod tests {
    use super::Ppi8255;

    #[test]
    fn after_reset_port_a_write_is_hidden_and_set_input_appears() {
        let mut ppi = Ppi8255::new();
        ppi.write_a(0xAA);
        assert_eq!(ppi.read_a(), 0);
        ppi.set_input(0, 0x55);
        assert_eq!(ppi.read_a(), 0x55);
    }

    #[test]
    fn mode_word_makes_port_a_output_while_port_b_stays_input() {
        let mut ppi = Ppi8255::new();
        // A output, B input, C both input
        ppi.write_control(0x8B);
        ppi.write_a(0xC3);
        ppi.set_input(1, 0x7E);
        assert_eq!(ppi.read_a(), 0xC3);
        assert_eq!(ppi.read_b(), 0x7E);
    }

    #[test]
    fn mode_1_request_leaves_previous_directions() {
        let mut ppi = Ppi8255::new();
        ppi.write_control(0x80); // all output
        ppi.write_a(0x11);
        assert_eq!(ppi.read_a(), 0x11);
        ppi.write_control(0xA0); // group A mode 1 — rejected
        assert_eq!(ppi.mode_word(), 0x80);
        assert_eq!(ppi.read_a(), 0x11);
    }

    #[test]
    fn bit_set_reset_flips_one_port_c_bit_and_leaves_the_rest() {
        let mut ppi = Ppi8255::new();
        // Port C all output
        ppi.write_control(0x80);
        ppi.write_c(0x00);
        // Set bit 3 (control = 0b0_011_1 → bit select 3, value 1)
        ppi.write_control(0x07);
        assert_eq!(ppi.read_c(), 0x08);
        // Set bit 0
        ppi.write_control(0x01);
        assert_eq!(ppi.read_c(), 0x09);
        // Clear bit 3
        ppi.write_control(0x06);
        assert_eq!(ppi.read_c(), 0x01);
    }
}
