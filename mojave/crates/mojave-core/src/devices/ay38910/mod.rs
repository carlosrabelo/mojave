//! AY-3-8910. Register file, tones, noise, envelope, mixer, I/O ports, and sample.

use crate::Device;

const TONE_DIVIDER: u32 = 16;
const REG_COUNT: usize = 16;
const NOISE_MASK: u32 = (1 << 17) - 1;

/// AY-3-8910. Address 0 selects a register; address 1 writes or reads it.
#[derive(Clone)]
pub struct Ay38910 {
    regs: [u8; REG_COUNT],
    selected: usize,
    tone_counter: [u16; 3],
    tone_out: [bool; 3],
    noise_counter: u16,
    noise_shift: u32,
    divider: u32,
    env_counter: u16,
    env_step: u8,
    env_holding: bool,
    env_attacking: bool,
    port_input: [u8; 2],
}

impl Ay38910 {
    /// Registers clear, tone and noise idle, envelope at rest.
    pub fn new() -> Self {
        Self {
            regs: [0; REG_COUNT],
            selected: 0,
            tone_counter: [1; 3],
            tone_out: [false; 3],
            noise_counter: 1,
            noise_shift: 1,
            divider: 0,
            env_counter: 1,
            env_step: 0,
            env_holding: false,
            env_attacking: false,
            port_input: [0; 2],
        }
    }

    /// Latch register index `index` (masked to `0x0F`).
    pub fn select(&mut self, index: u8) {
        self.selected = usize::from(index & 0x0F);
    }

    /// Store `value` in the selected register.
    pub fn write_data(&mut self, value: u8) {
        let index = self.selected;
        let mut stored = value;
        match index {
            1 | 3 | 5 => stored &= 0x0F,
            6 => stored &= 0x1F,
            8..=10 => stored &= 0x1F,
            13 => stored &= 0x0F,
            _ => {}
        }
        self.regs[index] = stored;
        if index == 13 {
            self.restart_envelope();
        }
    }

    /// Return the selected register. Port reads honour mixer direction bits.
    pub fn read_data(&self) -> u8 {
        match self.selected {
            14 => self.port_read(0),
            15 => self.port_read(1),
            _ => self.regs[self.selected],
        }
    }

    /// Selected register index.
    pub fn selected(&self) -> u8 {
        self.selected as u8
    }

    /// Register byte `index`.
    pub fn register(&self, index: usize) -> u8 {
        self.regs.get(index).copied().unwrap_or(0)
    }

    /// Drive external input on port A (`0`) or B (`1`).
    pub fn set_port_input(&mut self, port: usize, value: u8) {
        if port < 2 {
            self.port_input[port] = value;
        }
    }

    /// Current envelope volume level `0..=15`.
    pub fn envelope_level(&self) -> u8 {
        if self.env_attacking {
            self.env_step
        } else {
            15 - self.env_step
        }
    }

    /// 12-bit tone period for channel `0..2`.
    pub fn tone_period(&self, channel: usize) -> u16 {
        if channel > 2 {
            return 0;
        }
        let fine = u16::from(self.regs[channel * 2]);
        let coarse = u16::from(self.regs[channel * 2 + 1] & 0x0F);
        fine | (coarse << 8)
    }

    /// Mixed sample from the three channels, clamped to signed 16-bit.
    pub fn sample(&self) -> i16 {
        let mixer = self.regs[7];
        let noise_bit = self.noise_shift & 1 != 0;
        let env = self.envelope_level();
        let mut sum = 0i32;
        for channel in 0..3 {
            let tone_en = mixer & (1 << channel) == 0;
            let noise_en = mixer & (1 << (channel + 3)) == 0;
            if !tone_en && !noise_en {
                continue;
            }
            let mut gate = true;
            if tone_en {
                gate &= self.tone_out[channel];
            }
            if noise_en {
                gate &= noise_bit;
            }
            let amp = self.regs[8 + channel];
            let level = if amp & 0x10 != 0 { env } else { amp & 0x0F };
            sum += channel_step(gate, level);
        }
        sum.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    fn port_is_output(&self, port: usize) -> bool {
        self.regs[7] & (1 << (6 + port)) != 0
    }

    fn port_read(&self, port: usize) -> u8 {
        if self.port_is_output(port) {
            self.regs[14 + port]
        } else {
            self.port_input[port]
        }
    }

    fn envelope_period(&self) -> u16 {
        let fine = u16::from(self.regs[11]);
        let coarse = u16::from(self.regs[12]);
        Self::period_or_one(fine | (coarse << 8))
    }

    fn restart_envelope(&mut self) {
        let shape = self.regs[13];
        self.env_holding = false;
        self.env_step = 0;
        self.env_attacking = shape & 0x04 != 0;
        self.env_counter = self.envelope_period();
    }

    fn period_or_one(period: u16) -> u16 {
        if period == 0 { 1 } else { period }
    }

    fn envelope_clock(&mut self) {
        if self.env_holding {
            return;
        }
        if self.env_counter > 0 {
            self.env_counter -= 1;
        }
        if self.env_counter != 0 {
            return;
        }
        self.env_counter = self.envelope_period();

        if self.env_step < 15 {
            self.env_step += 1;
            return;
        }

        // End of a 16-step sweep.
        let shape = self.regs[13];
        let cont = shape & 0x08 != 0;
        let alt = shape & 0x02 != 0;
        let hold = shape & 0x01 != 0;

        if !cont {
            // One sweep then hold at 0.
            self.env_step = 0;
            self.env_attacking = true; // level = step = 0
            self.env_holding = true;
            return;
        }

        if hold {
            // Freeze at the last level of the finished sweep.
            self.env_holding = true;
            return;
        }

        // Continue: restart the sweep, optionally flipping direction.
        if alt {
            self.env_attacking = !self.env_attacking;
        }
        self.env_step = 0;
    }

    fn tone_clock(&mut self) {
        for channel in 0..3 {
            if self.tone_counter[channel] > 0 {
                self.tone_counter[channel] -= 1;
            }
            if self.tone_counter[channel] == 0 {
                let period = Self::period_or_one(self.tone_period(channel));
                self.tone_counter[channel] = period;
                self.tone_out[channel] = !self.tone_out[channel];
            }
        }

        if self.noise_counter > 0 {
            self.noise_counter -= 1;
        }
        if self.noise_counter == 0 {
            let period = Self::period_or_one(u16::from(self.regs[6] & 0x1F));
            self.noise_counter = period;
            let bit0 = self.noise_shift & 1;
            let bit3 = (self.noise_shift >> 3) & 1;
            let feedback = bit0 ^ bit3;
            self.noise_shift = ((self.noise_shift >> 1) | (feedback << 16)) & NOISE_MASK;
        }

        self.envelope_clock();
    }
}

impl Default for Ay38910 {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Ay38910 {
    fn read(&mut self, address: u16) -> u8 {
        match address & 1 {
            0 => self.selected(),
            _ => self.read_data(),
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address & 1 {
            0 => self.select(value),
            _ => self.write_data(value),
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.divider += 1;
            if self.divider >= TONE_DIVIDER {
                self.divider = 0;
                self.tone_clock();
            }
        }
    }
}

fn channel_step(gate: bool, level: u8) -> i32 {
    if level == 0 {
        return 0;
    }
    let signed_step = if gate { 1i32 } else { -1i32 };
    signed_step * i32::from(level) / 15
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Ay38910;

    #[test]
    fn select_write_read_returns_the_fine_period() {
        let mut ay = Ay38910::new();
        ay.select(0);
        ay.write_data(0x34);
        ay.select(1);
        ay.write_data(0x05);
        ay.select(0);
        assert_eq!(ay.read_data(), 0x34);
        assert_eq!(ay.tone_period(0), 0x534);
    }

    #[test]
    fn mixer_tone_enable_makes_sample_nonzero_and_disable_silences_it() {
        let mut ay = Ay38910::new();
        ay.select(0);
        ay.write_data(0x01); // period 1
        ay.select(1);
        ay.write_data(0x00);
        ay.select(8);
        ay.write_data(0x0F); // amplitude 15
        ay.select(7);
        ay.write_data(0x3E); // tone A on (bit 0 clear), noise off
        ay.tick(16); // one tone step → flip
        assert_ne!(ay.sample(), 0);

        ay.select(7);
        ay.write_data(0x3F); // tone A off
        assert_eq!(ay.sample(), 0);
    }

    #[test]
    fn device_ports_select_and_write() {
        let mut ay = Ay38910::new();
        ay.write(0, 0);
        ay.write(1, 0xAB);
        ay.write(0, 0);
        assert_eq!(ay.read(1), 0xAB);
    }

    #[test]
    fn envelope_attack_then_hold_at_zero_when_continue_clear() {
        let mut ay = Ay38910::new();
        ay.select(11);
        ay.write_data(0x01); // period 1
        ay.select(12);
        ay.write_data(0x00);
        // shape: attack, continue clear → one up-sweep then hold at 0
        ay.select(13);
        ay.write_data(0x04);
        assert_eq!(ay.envelope_level(), 0);

        // 15 period steps of period 1 → peak of the attack sweep
        for _ in 0..15 {
            ay.tick(16);
        }
        assert_eq!(ay.envelope_level(), 15);

        // Next step ends the sweep and holds at 0
        ay.tick(16);
        assert_eq!(ay.envelope_level(), 0);
        ay.tick(16 * 8);
        assert_eq!(ay.envelope_level(), 0);
    }

    #[test]
    fn port_a_input_returns_set_value_when_direction_is_input() {
        let mut ay = Ay38910::new();
        ay.select(7);
        ay.write_data(0x00); // port A input (bit 6 clear)
        ay.set_port_input(0, 0x5A);
        ay.select(14);
        assert_eq!(ay.read_data(), 0x5A);
    }

    #[test]
    fn port_a_output_returns_latch() {
        let mut ay = Ay38910::new();
        ay.select(7);
        ay.write_data(0x40); // port A output
        ay.select(14);
        ay.write_data(0xC3);
        ay.set_port_input(0, 0x11);
        assert_eq!(ay.read_data(), 0xC3);
    }
}
