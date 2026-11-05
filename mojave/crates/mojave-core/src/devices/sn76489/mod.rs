//! SN76489 (Master System PSG). Latch protocol, tone, noise, and mixed sample.

use crate::Device;

const TONE_DIVIDER: u32 = 16;
const CHANNELS: usize = 4;
const NOISE_RESET: u16 = 0x8000;
const NOISE_WHITE: u8 = 0x04;

/// Master System SN76489. Write-only; reads return `0xFF`.
#[derive(Clone)]
pub struct Sn76489 {
    periods: [u16; 3],
    attenuations: [u8; CHANNELS],
    noise_control: u8,
    noise_shift: u16,
    noise_counter: u16,
    tone_out: [bool; 3],
    counters: [u16; 3],
    latch_channel: usize,
    latch_volume: bool,
    divider: u32,
}

impl Sn76489 {
    /// All channels silent, periods 0, noise shift `0x8000`.
    pub fn new() -> Self {
        Self {
            periods: [0; 3],
            attenuations: [0xF; CHANNELS],
            noise_control: 0,
            noise_shift: NOISE_RESET,
            noise_counter: 0x10,
            tone_out: [false; 3],
            counters: [1; 3],
            latch_channel: 0,
            latch_volume: false,
            divider: 0,
        }
    }

    /// 10-bit tone period for channel `0..2`.
    pub fn tone_period(&self, channel: usize) -> u16 {
        self.periods.get(channel).copied().unwrap_or(0) & 0x3FF
    }

    /// Attenuation nibble for channel `0..3` (`0x0` loudest, `0xF` silent).
    pub fn attenuation(&self, channel: usize) -> u8 {
        self.attenuations.get(channel).copied().unwrap_or(0xF) & 0x0F
    }

    /// Latched noise control (low 3 bits).
    pub fn noise_control(&self) -> u8 {
        self.noise_control & 0x07
    }

    /// Current 16-bit noise shift register.
    pub fn noise_shift(&self) -> u16 {
        self.noise_shift
    }

    /// Square polarity for tone channel `0..2`.
    pub fn tone_output(&self, channel: usize) -> bool {
        self.tone_out.get(channel).copied().unwrap_or(false)
    }

    /// Mixed sample from the four channels, clamped to signed 16-bit.
    pub fn sample(&self) -> i16 {
        let mut sum = 0i32;
        for channel in 0..3 {
            sum += channel_step(self.tone_out[channel], self.attenuations[channel]);
        }
        let noise_out = self.noise_shift & 1 != 0;
        sum += channel_step(noise_out, self.attenuations[3]);
        sum.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    fn noise_rate(&self) -> u16 {
        match self.noise_control & 0x03 {
            0 => 0x10,
            1 => 0x20,
            2 => 0x40,
            _ => {
                let period = self.periods[2] & 0x3FF;
                if period == 0 { 1 } else { period }
            }
        }
    }

    fn write_byte(&mut self, value: u8) {
        if value & 0x80 != 0 {
            self.latch_channel = usize::from((value >> 5) & 0x03);
            self.latch_volume = value & 0x10 != 0;
            let payload = value & 0x0F;
            if self.latch_volume {
                self.attenuations[self.latch_channel] = payload;
            } else if self.latch_channel < 3 {
                let period = &mut self.periods[self.latch_channel];
                *period = (*period & 0x3F0) | u16::from(payload);
            } else {
                self.noise_control = payload & 0x07;
                self.noise_shift = NOISE_RESET;
                self.noise_counter = self.noise_rate();
            }
        } else if self.latch_channel < 3 {
            let period = &mut self.periods[self.latch_channel];
            *period = (*period & 0x00F) | (u16::from(value & 0x3F) << 4);
        }
    }

    fn shift_noise(&mut self) {
        let bit0 = self.noise_shift & 1;
        let feedback = if self.noise_control & NOISE_WHITE != 0 {
            bit0 ^ ((self.noise_shift >> 3) & 1)
        } else {
            bit0
        };
        self.noise_shift = (self.noise_shift >> 1) | (feedback << 15);
    }

    fn tone_clock(&mut self) {
        for channel in 0..3 {
            if self.counters[channel] > 0 {
                self.counters[channel] -= 1;
            }
            if self.counters[channel] == 0 {
                let period = self.periods[channel] & 0x3FF;
                self.counters[channel] = if period == 0 { 1 } else { period };
                self.tone_out[channel] = !self.tone_out[channel];
            }
        }

        if self.noise_counter > 0 {
            self.noise_counter -= 1;
        }
        if self.noise_counter == 0 {
            self.shift_noise();
            self.noise_counter = self.noise_rate();
        }
    }
}

impl Default for Sn76489 {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Sn76489 {
    fn read(&mut self, _address: u16) -> u8 {
        0xFF
    }

    fn write(&mut self, _address: u16, value: u8) {
        self.write_byte(value);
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

fn channel_step(output: bool, attenuation: u8) -> i32 {
    let att = attenuation & 0x0F;
    if att == 0x0F {
        return 0;
    }
    let signed_step = if output { 1i32 } else { -1i32 };
    signed_step * i32::from(15 - att) / 15
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::{NOISE_RESET, Sn76489, TONE_DIVIDER};

    fn ticks_for_noise_steps(steps: u32, rate: u16) -> u32 {
        steps * u32::from(rate) * TONE_DIVIDER
    }

    #[test]
    fn a_tone_latch_then_high_byte_reads_back_as_the_ten_bit_period() {
        let mut psg = Sn76489::new();
        // Latch channel 0 tone data, low nibble 5.
        psg.write(0, 0x85);
        psg.write(0, 0x2A); // high 6 bits = 0x2A → period 0x2A5
        assert_eq!(psg.tone_period(0), 0x2A5);
        assert_eq!(psg.read(0), 0xFF);
    }

    #[test]
    fn attenuation_f_silences_and_zero_with_a_flip_makes_sample_nonzero() {
        let mut psg = Sn76489::new();
        psg.write(0, 0x81); // channel 0 period low 1
        psg.write(0, 0x00); // high 0 → period 1
        psg.write(0, 0x9F); // channel 0 attenuation F
        psg.tick(16); // one tone step → flip
        assert!(psg.tone_output(0));
        assert_eq!(psg.sample(), 0);

        psg.write(0, 0x90); // channel 0 attenuation 0 (loudest)
        assert_ne!(psg.sample(), 0);
    }

    #[test]
    fn reset_silences_every_channel_and_clears_periods() {
        let mut psg = Sn76489::new();
        psg.write(0, 0x83);
        psg.write(0, 0x10);
        psg.write(0, 0x90);
        psg.reset();
        assert_eq!(psg.tone_period(0), 0);
        assert_eq!(psg.attenuation(0), 0xF);
        assert_eq!(psg.noise_shift(), NOISE_RESET);
        assert_eq!(psg.sample(), 0);
    }

    #[test]
    fn white_noise_changes_the_shift_register() {
        let mut psg = Sn76489::new();
        psg.write(0, 0xE4); // channel 3 data: white, rate 0x10
        assert_eq!(psg.noise_shift(), NOISE_RESET);
        psg.tick(ticks_for_noise_steps(1, 0x10));
        assert_ne!(psg.noise_shift(), NOISE_RESET);
        assert_eq!(psg.noise_shift(), 0x4000);
    }

    #[test]
    fn periodic_noise_rotates_bit_0() {
        let mut psg = Sn76489::new();
        psg.write(0, 0xE0); // channel 3 data: periodic, rate 0x10
        // 15 shifts: 0x8000 → 0x0001; the next feeds bit 0 back to bit 15.
        psg.tick(ticks_for_noise_steps(15, 0x10));
        assert_eq!(psg.noise_shift(), 0x0001);
        psg.tick(ticks_for_noise_steps(1, 0x10));
        assert_eq!(psg.noise_shift(), NOISE_RESET);
    }

    #[test]
    fn noise_rate_three_follows_tone_channel_two_period() {
        let mut psg = Sn76489::new();
        psg.write(0, 0xC2); // channel 2 period low 2
        psg.write(0, 0x00); // high 0 → period 2
        psg.write(0, 0xE3); // noise: periodic, rate = tone 2
        psg.tick(ticks_for_noise_steps(1, 2));
        assert_eq!(psg.noise_shift(), 0x4000);
    }
}
