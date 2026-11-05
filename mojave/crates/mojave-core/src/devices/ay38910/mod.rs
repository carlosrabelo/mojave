//! AY-3-8910. Register file, three tones, noise, mixer, and mixed sample.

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
}

impl Ay38910 {
    /// Registers clear, tone and noise idle.
    pub fn new() -> Self {
        Self {
            regs: [0; REG_COUNT],
            selected: 0,
            tone_counter: [1; 3],
            tone_out: [false; 3],
            noise_counter: 1,
            noise_shift: 1,
            divider: 0,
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
            _ => {}
        }
        self.regs[index] = stored;
    }

    /// Return the selected register.
    pub fn read_data(&self) -> u8 {
        self.regs[self.selected]
    }

    /// Selected register index.
    pub fn selected(&self) -> u8 {
        self.selected as u8
    }

    /// Register byte `index`.
    pub fn register(&self, index: usize) -> u8 {
        self.regs.get(index).copied().unwrap_or(0)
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
            let level = if amp & 0x10 != 0 {
                0 // envelope wired in the next task
            } else {
                amp & 0x0F
            };
            sum += channel_step(gate, level);
        }
        sum.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    fn period_or_one(period: u16) -> u16 {
        if period == 0 { 1 } else { period }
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
}
