//! NTSC NES APU. Pulse, triangle, noise, length table, and a mixed sample.

use crate::Device;

/// Length-counter lookup, bits 7–3 of the length/timer-high register.
const LENGTH_TABLE: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22,
    192, 24, 72, 26, 16, 28, 32, 30,
];

/// Noise period in APU clocks, NTSC.
const NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

/// Pulse duty sequences, 8 steps, MSB first.
const DUTY: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0], // 01000000
    [0, 1, 1, 0, 0, 0, 0, 0], // 01100000
    [0, 1, 1, 1, 1, 0, 0, 0], // 01111000
    [1, 0, 0, 1, 1, 1, 1, 1], // 10011111
];

const TRI_SEQUENCE: [u8; 32] = [
    15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
    13, 14, 15,
];

#[derive(Clone, Copy)]
struct Pulse {
    duty: u8,
    /// Constant volume when set; else envelope decay (stubbed at 15 until frame task).
    const_vol: bool,
    volume: u8,
    sweep_enabled: bool,
    sweep_negate: bool,
    sweep_shift: u8,
    sweep_period: u8,
    timer: u16,
    timer_load: u16,
    length: u8,
    duty_step: u8,
    enabled: bool,
}

impl Pulse {
    fn silent() -> Self {
        Self {
            duty: 0,
            const_vol: false,
            volume: 0,
            sweep_enabled: false,
            sweep_negate: false,
            sweep_shift: 0,
            sweep_period: 0,
            timer: 0,
            timer_load: 0,
            length: 0,
            duty_step: 0,
            enabled: false,
        }
    }

    fn audible(&self) -> bool {
        self.enabled && self.length > 0 && self.timer_load >= 8 && self.volume > 0
    }

    fn sample(&self) -> i16 {
        if !self.audible() {
            return 0;
        }
        // Sweep mute when shift would overflow is deferred; period < 8 already silent.
        let on = DUTY[usize::from(self.duty & 3)][usize::from(self.duty_step & 7)];
        if on == 0 {
            return 0;
        }
        i16::from(self.volume) * 256
    }
}

#[derive(Clone, Copy)]
struct Triangle {
    linear_reload: u8,
    linear: u8,
    control: bool,
    timer: u16,
    timer_load: u16,
    length: u8,
    step: u8,
    enabled: bool,
}

impl Triangle {
    fn silent() -> Self {
        Self {
            linear_reload: 0,
            linear: 0,
            control: false,
            timer: 0,
            timer_load: 0,
            length: 0,
            step: 0,
            enabled: false,
        }
    }

    fn audible(&self) -> bool {
        self.enabled && self.length > 0 && self.linear > 0
    }

    fn sample(&self) -> i16 {
        if !self.audible() {
            return 0;
        }
        // Ramp centered around silence.
        let level = i16::from(TRI_SEQUENCE[usize::from(self.step & 31)]);
        (level - 8) * 512
    }
}

#[derive(Clone, Copy)]
struct Noise {
    const_vol: bool,
    volume: u8,
    mode: bool,
    period_index: u8,
    timer: u16,
    length: u8,
    shift: u16,
    enabled: bool,
}

impl Noise {
    fn silent() -> Self {
        Self {
            const_vol: false,
            volume: 0,
            mode: false,
            period_index: 0,
            timer: 0,
            length: 0,
            shift: 1,
            enabled: false,
        }
    }

    fn period(&self) -> u16 {
        NOISE_PERIODS[usize::from(self.period_index & 0x0F)]
    }

    fn audible(&self) -> bool {
        self.enabled && self.length > 0 && self.volume > 0
    }

    fn sample(&self) -> i16 {
        if !self.audible() || self.shift & 1 != 0 {
            return 0;
        }
        i16::from(self.volume) * 256
    }
}

/// NTSC APU. Offsets are from `$4000`. DMC registers latch only.
#[derive(Clone)]
pub struct Apu {
    pulse: [Pulse; 2],
    triangle: Triangle,
    noise: Noise,
    dmc: [u8; 4],
    /// Bit 6 of `$4017` inhibits frame IRQ (used by the next task).
    #[allow(dead_code)]
    frame_inhibit: bool,
    /// Bit 7 of `$4017` selects 5-step mode (used by the next task).
    #[allow(dead_code)]
    frame_five_step: bool,
    /// Odd CPU cycle → APU clock for pulse/noise.
    cpu_odd: bool,
}

impl Apu {
    /// Channels silent, noise shift seeded, DMC clear.
    pub fn new() -> Self {
        Self {
            pulse: [Pulse::silent(); 2],
            triangle: Triangle::silent(),
            noise: Noise::silent(),
            dmc: [0; 4],
            frame_inhibit: false,
            frame_five_step: false,
            cpu_odd: false,
        }
    }

    /// Mixed sample from enabled channels with non-zero length.
    pub fn sample(&self) -> i16 {
        let sum = i32::from(self.pulse[0].sample())
            + i32::from(self.pulse[1].sample())
            + i32::from(self.triangle.sample())
            + i32::from(self.noise.sample());
        sum.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    /// Length counter for pulse `0` or `1` (tests).
    pub fn pulse_length(&self, which: usize) -> u8 {
        self.pulse.get(which).map(|p| p.length).unwrap_or(0)
    }

    /// Current duty step for pulse `0` or `1` (tests).
    pub fn pulse_duty_step(&self, which: usize) -> u8 {
        self.pulse.get(which).map(|p| p.duty_step).unwrap_or(0)
    }

    fn write_pulse_reg(&mut self, which: usize, offset: u8, value: u8) {
        let p = &mut self.pulse[which];
        match offset {
            0 => {
                p.duty = value >> 6;
                p.const_vol = value & 0x10 != 0;
                p.volume = value & 0x0F;
            }
            1 => {
                p.sweep_enabled = value & 0x80 != 0;
                p.sweep_period = (value >> 4) & 0x07;
                p.sweep_negate = value & 0x08 != 0;
                p.sweep_shift = value & 0x07;
            }
            2 => {
                p.timer_load = (p.timer_load & 0x700) | u16::from(value);
                p.timer = p.timer_load;
            }
            3 => {
                p.timer_load = (p.timer_load & 0x0FF) | (u16::from(value & 0x07) << 8);
                p.timer = p.timer_load;
                if p.enabled {
                    p.length = LENGTH_TABLE[usize::from(value >> 3)];
                }
                p.duty_step = 0;
                if !p.const_vol {
                    p.volume = 15;
                }
            }
            _ => {}
        }
    }

    fn write_status(&mut self, value: u8) {
        self.pulse[0].enabled = value & 0x01 != 0;
        self.pulse[1].enabled = value & 0x02 != 0;
        self.triangle.enabled = value & 0x04 != 0;
        self.noise.enabled = value & 0x08 != 0;
        // Bit 4 latches DMC enable without fetching.
        let _dmc_enable = value & 0x10 != 0;
        if !self.pulse[0].enabled {
            self.pulse[0].length = 0;
        }
        if !self.pulse[1].enabled {
            self.pulse[1].length = 0;
        }
        if !self.triangle.enabled {
            self.triangle.length = 0;
        }
        if !self.noise.enabled {
            self.noise.length = 0;
        }
    }

    fn read_status(&self) -> u8 {
        let mut value = 0u8;
        if self.pulse[0].length > 0 {
            value |= 0x01;
        }
        if self.pulse[1].length > 0 {
            value |= 0x02;
        }
        if self.triangle.length > 0 {
            value |= 0x04;
        }
        if self.noise.length > 0 {
            value |= 0x08;
        }
        // DMC active stays 0.
        value
    }

    fn clock_pulse(p: &mut Pulse) {
        if p.timer == 0 {
            p.timer = p.timer_load;
            p.duty_step = p.duty_step.wrapping_add(1) & 7;
        } else {
            p.timer -= 1;
        }
    }

    fn clock_noise(n: &mut Noise) {
        if n.timer == 0 {
            n.timer = n.period();
            let bit0 = n.shift & 1;
            let other = if n.mode {
                (n.shift >> 6) & 1
            } else {
                (n.shift >> 1) & 1
            };
            let feedback = bit0 ^ other;
            n.shift >>= 1;
            n.shift |= feedback << 14;
        } else {
            n.timer -= 1;
        }
    }

    fn clock_triangle(t: &mut Triangle) {
        if t.timer == 0 {
            t.timer = t.timer_load;
            if t.audible() {
                t.step = t.step.wrapping_add(1) & 31;
            }
        } else {
            t.timer -= 1;
        }
    }
}

impl Default for Apu {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Apu {
    fn read(&mut self, address: u16) -> u8 {
        match address {
            0x09 | 0x0D => 0xFF,
            0x15 => self.read_status(),
            0x10..=0x13 => self.dmc[usize::from(address - 0x10)],
            // Pulse / triangle / noise are write-oriented; open bus for unspecified reads.
            _ => 0,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match address {
            0x00..=0x03 => self.write_pulse_reg(0, address as u8, value),
            0x04..=0x07 => self.write_pulse_reg(1, (address - 0x04) as u8, value),
            0x08 => {
                self.triangle.control = value & 0x80 != 0;
                self.triangle.linear_reload = value & 0x7F;
            }
            0x0A => {
                self.triangle.timer_load = (self.triangle.timer_load & 0x700) | u16::from(value);
                self.triangle.timer = self.triangle.timer_load;
            }
            0x0B => {
                self.triangle.timer_load =
                    (self.triangle.timer_load & 0x0FF) | (u16::from(value & 0x07) << 8);
                self.triangle.timer = self.triangle.timer_load;
                if self.triangle.enabled {
                    self.triangle.length = LENGTH_TABLE[usize::from(value >> 3)];
                }
                // Without the frame counter yet, reload the linear counter on length write.
                self.triangle.linear = self.triangle.linear_reload;
            }
            0x0C => {
                self.noise.const_vol = value & 0x10 != 0;
                self.noise.volume = value & 0x0F;
            }
            0x0E => {
                self.noise.mode = value & 0x80 != 0;
                self.noise.period_index = value & 0x0F;
                self.noise.timer = self.noise.period();
            }
            0x0F => {
                if self.noise.enabled {
                    self.noise.length = LENGTH_TABLE[usize::from(value >> 3)];
                }
                if !self.noise.const_vol {
                    self.noise.volume = 15;
                }
            }
            0x10..=0x13 => self.dmc[usize::from(address - 0x10)] = value,
            0x15 => self.write_status(value),
            0x17 => {
                self.frame_five_step = value & 0x80 != 0;
                self.frame_inhibit = value & 0x40 != 0;
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            // Triangle counts CPU clocks.
            Self::clock_triangle(&mut self.triangle);
            // Pulse and noise count APU clocks (every other CPU cycle).
            if self.cpu_odd {
                Self::clock_pulse(&mut self.pulse[0]);
                Self::clock_pulse(&mut self.pulse[1]);
                Self::clock_noise(&mut self.noise);
            }
            self.cpu_odd = !self.cpu_odd;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Apu;

    #[test]
    fn a_pulse_timer_and_length_read_back_and_the_duty_advances() {
        let mut apu = Apu::new();
        apu.write(0x15, 0x01);
        apu.write(0x00, 0x1F); // duty 0, constant vol 15
        apu.write(0x02, 0x00); // timer low 0 → period 1 APU clock
        apu.write(0x03, 0x08); // length index 1 → 254, timer high 0
        assert_eq!(apu.pulse_length(0), 254);
        assert_eq!(apu.read(0x15) & 0x01, 0x01);
        assert_eq!(apu.pulse_duty_step(0), 0);
        // Period = 0 + 1 = 1 APU clock. One APU clock = 2 CPU ticks.
        apu.tick(2);
        assert_eq!(apu.pulse_duty_step(0), 1);
        apu.tick(2);
        assert_eq!(apu.pulse_duty_step(0), 2);
    }

    #[test]
    fn enabling_pulse_1_makes_sample_nonzero_and_disable_silences_it() {
        let mut apu = Apu::new();
        apu.write(0x15, 0x01);
        // Duty 3 (10011111) is high at step 0; period ≥ 8 so the channel is not muted.
        apu.write(0x00, 0xFF);
        apu.write(0x02, 0x10);
        apu.write(0x03, 0x08);
        assert_ne!(apu.sample(), 0);
        apu.write(0x15, 0x00);
        assert_eq!(apu.pulse_length(0), 0);
        assert_eq!(apu.sample(), 0);
    }

    #[test]
    fn triangle_and_noise_contribute_when_enabled() {
        let mut apu = Apu::new();
        apu.write(0x15, 0x0C);
        apu.write(0x08, 0x7F);
        apu.write(0x0A, 0x00);
        apu.write(0x0B, 0x08);
        assert_ne!(apu.sample(), 0);
        assert_eq!(apu.read(0x15) & 0x04, 0x04);

        let mut apu = Apu::new();
        apu.write(0x15, 0x08);
        apu.write(0x0C, 0x1F);
        apu.write(0x0E, 0x00);
        apu.write(0x0F, 0x08);
        assert_eq!(apu.read(0x15) & 0x08, 0x08);
        // Shift bit 0 starts at 1 → silence; clock until the channel speaks.
        let mut heard = false;
        for _ in 0..64 {
            apu.tick(2);
            if apu.sample() != 0 {
                heard = true;
                break;
            }
        }
        assert!(heard);
    }

    #[test]
    fn dmc_registers_latch_and_unused_reads_are_ff() {
        let mut apu = Apu::new();
        apu.write(0x10, 0xAB);
        assert_eq!(apu.read(0x10), 0xAB);
        assert_eq!(apu.read(0x09), 0xFF);
        assert_eq!(apu.read(0x0D), 0xFF);
    }
}
