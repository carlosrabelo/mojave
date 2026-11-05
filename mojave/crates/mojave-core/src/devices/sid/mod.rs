//! MOS 6581 SID. Registers, oscillators, waveforms, and a mixed sample.

use crate::Device;

const REG_MASK: u16 = 0x1F;
const GATE: u8 = 0x01;
const SYNC: u8 = 0x02;
const RING: u8 = 0x04;
const TEST: u8 = 0x08;
const TRI: u8 = 0x10;
const SAW: u8 = 0x20;
const PULSE: u8 = 0x40;
const NOISE: u8 = 0x80;
const MUTE_VOICE3: u8 = 0x80;

/// Attack times in milliseconds for the 4-bit attack index.
const ATTACK_MS: [u32; 16] = [
    2, 8, 16, 24, 38, 56, 68, 80, 100, 250, 500, 800, 1000, 3000, 5000, 8000,
];
/// Decay and release times in milliseconds for the 4-bit index.
const DECAY_RELEASE_MS: [u32; 16] = [
    6, 24, 48, 72, 114, 168, 204, 240, 300, 750, 1500, 2400, 3000, 9000, 15000, 24000,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvState {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
struct Voice {
    accumulator: u32,
    shift: u32,
    env: u8,
    env_state: EnvState,
    env_tick: u32,
    env_period: u32,
}

impl Voice {
    fn silent() -> Self {
        Self {
            accumulator: 0,
            shift: 0x7F_FFFF,
            env: 0,
            env_state: EnvState::Idle,
            env_tick: 0,
            env_period: 1,
        }
    }
}

/// MOS 6581. Offsets are masked with `0x1F`. Filter registers latch only.
#[derive(Clone)]
pub struct Sid {
    regs: [u8; 32],
    voices: [Voice; 3],
    /// Accumulator before this tick, for sync wrap detection.
    prev_acc: [u32; 3],
    pot_x: u8,
    pot_y: u8,
    clock_hz: u32,
}

impl Sid {
    /// Silent voices, clear registers, 1 MHz clock until the machine sets one.
    pub fn new() -> Self {
        Self {
            regs: [0; 32],
            voices: [Voice::silent(); 3],
            prev_acc: [0; 3],
            pot_x: 0,
            pot_y: 0,
            clock_hz: 1_000_000,
        }
    }

    /// Chip ticks per second. Envelope tables scale from this.
    pub fn set_clock_hz(&mut self, clock_hz: u32) {
        self.clock_hz = clock_hz.max(1);
    }

    /// Potentiometer X level read at `0x19`.
    pub fn set_pot_x(&mut self, value: u8) {
        self.pot_x = value;
    }

    /// Potentiometer Y level read at `0x1A`.
    pub fn set_pot_y(&mut self, value: u8) {
        self.pot_y = value;
    }

    /// Envelope level for `voice` (0..2), 0–255.
    pub fn envelope(&self, voice: usize) -> u8 {
        self.voices.get(voice).map(|v| v.env).unwrap_or(0)
    }

    /// Mixed sample: voices shaped by envelopes, scaled by volume, clamped to `i16`.
    pub fn sample(&self) -> i16 {
        let volume = i32::from(self.regs[0x18] & 0x0F);
        let mut sum = 0i32;
        for (index, voice) in self.voices.iter().enumerate() {
            if index == 2 && self.regs[0x18] & MUTE_VOICE3 != 0 {
                continue;
            }
            let wave = i32::from(self.waveform(index));
            let centered = wave - 0x800;
            sum += centered * i32::from(voice.env) / 255;
        }
        let scaled = sum * volume / 15;
        scaled.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
    }

    fn frequency(&self, voice: usize) -> u16 {
        let base = voice * 7;
        u16::from(self.regs[base]) | (u16::from(self.regs[base + 1]) << 8)
    }

    fn pulse_width(&self, voice: usize) -> u16 {
        let base = voice * 7;
        u16::from(self.regs[base + 2]) | (u16::from(self.regs[base + 3] & 0x0F) << 8)
    }

    fn control(&self, voice: usize) -> u8 {
        self.regs[voice * 7 + 4]
    }

    fn attack_decay(&self, voice: usize) -> u8 {
        self.regs[voice * 7 + 5]
    }

    fn sustain_release(&self, voice: usize) -> u8 {
        self.regs[voice * 7 + 6]
    }

    fn sustain_level(sr: u8) -> u8 {
        (sr >> 4) * 17
    }

    fn ticks_per_step(clock_hz: u32, ms: u32) -> u32 {
        let total = ms.saturating_mul(clock_hz / 1000);
        (total / 255).max(1)
    }

    fn waveform(&self, voice: usize) -> u16 {
        let control = self.control(voice);
        let acc = self.voices[voice].accumulator;
        let mut out = 0x0FFFu16;
        let mut any = false;

        if control & TRI != 0 {
            let prev = self.voices[(voice + 2) % 3].accumulator;
            let mut msb = acc & 0x80_0000;
            if control & RING != 0 {
                msb ^= prev & 0x80_0000;
            }
            let mut tri = ((acc >> 11) & 0x0FFE) as u16;
            if msb != 0 {
                tri ^= 0x0FFF;
            }
            out &= tri;
            any = true;
        }
        if control & SAW != 0 {
            out &= (acc >> 12) as u16;
            any = true;
        }
        if control & PULSE != 0 {
            let pw = self.pulse_width(voice);
            let pulse = if (acc >> 12) as u16 >= pw { 0x0FFF } else { 0 };
            out &= pulse;
            any = true;
        }
        if control & NOISE != 0 {
            out &= noise_output(self.voices[voice].shift);
            any = true;
        }
        if any { out } else { 0 }
    }

    fn write_control(&mut self, voice: usize, value: u8) {
        let base = voice * 7 + 4;
        let was_gate = self.regs[base] & GATE != 0;
        self.regs[base] = value;
        let gate = value & GATE != 0;
        if value & TEST != 0 {
            self.voices[voice].accumulator = 0;
        }
        if gate && !was_gate {
            self.start_attack(voice);
        } else if !gate && was_gate {
            self.start_release(voice);
        }
    }

    fn start_attack(&mut self, voice: usize) {
        let ms = ATTACK_MS[usize::from(self.attack_decay(voice) >> 4)];
        let v = &mut self.voices[voice];
        v.env_state = EnvState::Attack;
        v.env_tick = 0;
        v.env_period = Self::ticks_per_step(self.clock_hz, ms);
    }

    fn start_decay(&mut self, voice: usize) {
        let ms = DECAY_RELEASE_MS[usize::from(self.attack_decay(voice) & 0x0F)];
        let v = &mut self.voices[voice];
        v.env_state = EnvState::Decay;
        v.env_tick = 0;
        v.env_period = Self::ticks_per_step(self.clock_hz, ms);
    }

    fn start_release(&mut self, voice: usize) {
        let ms = DECAY_RELEASE_MS[usize::from(self.sustain_release(voice) & 0x0F)];
        let v = &mut self.voices[voice];
        v.env_state = EnvState::Release;
        v.env_tick = 0;
        v.env_period = Self::ticks_per_step(self.clock_hz, ms);
    }

    fn tick_envelope(&mut self, voice: usize) {
        let sustain = Self::sustain_level(self.sustain_release(voice));
        let period = self.voices[voice].env_period;
        let state = self.voices[voice].env_state;
        match state {
            EnvState::Idle | EnvState::Sustain => {}
            EnvState::Attack => {
                self.voices[voice].env_tick += 1;
                if self.voices[voice].env_tick >= period {
                    self.voices[voice].env_tick = 0;
                    self.voices[voice].env = self.voices[voice].env.saturating_add(1);
                    if self.voices[voice].env == 0xFF {
                        self.start_decay(voice);
                    }
                }
            }
            EnvState::Decay => {
                self.voices[voice].env_tick += 1;
                if self.voices[voice].env_tick >= period {
                    self.voices[voice].env_tick = 0;
                    if self.voices[voice].env > sustain {
                        self.voices[voice].env -= 1;
                    }
                    if self.voices[voice].env <= sustain {
                        self.voices[voice].env = sustain;
                        self.voices[voice].env_state = EnvState::Sustain;
                    }
                }
            }
            EnvState::Release => {
                self.voices[voice].env_tick += 1;
                if self.voices[voice].env_tick >= period {
                    self.voices[voice].env_tick = 0;
                    if self.voices[voice].env > 0 {
                        self.voices[voice].env -= 1;
                    } else {
                        self.voices[voice].env_state = EnvState::Idle;
                    }
                }
            }
        }
    }

    fn tick_once(&mut self) {
        for (index, voice) in self.voices.iter().enumerate() {
            self.prev_acc[index] = voice.accumulator;
        }
        let mut next = [0u32; 3];
        for (index, slot) in next.iter_mut().enumerate() {
            let control = self.control(index);
            let freq = u32::from(self.frequency(index));
            let prev = (index + 2) % 3;
            let prev_freq = u32::from(self.frequency(prev));
            let prev_control = self.control(prev);
            let prev_next = if prev_control & TEST != 0 {
                0
            } else {
                (self.prev_acc[prev] + prev_freq) & 0xFF_FFFF
            };
            let wrapped = self.prev_acc[prev] & 0x80_0000 != 0 && prev_next & 0x80_0000 == 0;
            let hold = control & TEST != 0 || (control & SYNC != 0 && wrapped);
            *slot = if hold {
                0
            } else {
                (self.prev_acc[index] + freq) & 0xFF_FFFF
            };
        }
        for (index, &acc) in next.iter().enumerate() {
            let before = self.voices[index].accumulator;
            self.voices[index].accumulator = acc;
            if before & (1 << 19) == 0 && acc & (1 << 19) != 0 {
                let shift = self.voices[index].shift;
                let bit0 = ((shift >> 22) ^ (shift >> 17)) & 1;
                self.voices[index].shift = ((shift << 1) | bit0) & 0x7F_FFFF;
            }
            self.tick_envelope(index);
        }
    }
}

impl Default for Sid {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Sid {
    fn read(&mut self, address: u16) -> u8 {
        match usize::from(address & REG_MASK) {
            0x19 => self.pot_x,
            0x1A => self.pot_y,
            0x1B => (self.waveform(2) >> 4) as u8,
            0x1C => self.voices[2].env,
            offset => self.regs[offset],
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        let offset = usize::from(address & REG_MASK);
        match offset {
            0x04 | 0x0B | 0x12 => self.write_control(offset / 7, value),
            0x19..=0x1C => {}
            _ => self.regs[offset] = value,
        }
    }

    fn reset(&mut self) {
        self.regs = [0; 32];
        self.voices = [Voice::silent(); 3];
        self.prev_acc = [0; 3];
        self.pot_x = 0;
        self.pot_y = 0;
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            self.tick_once();
        }
    }
}

fn noise_output(shift: u32) -> u16 {
    ((((shift >> 22) & 1) << 11)
        | (((shift >> 20) & 1) << 10)
        | (((shift >> 16) & 1) << 9)
        | (((shift >> 13) & 1) << 8)
        | (((shift >> 11) & 1) << 7)
        | (((shift >> 7) & 1) << 6)
        | (((shift >> 4) & 1) << 5)
        | (((shift >> 2) & 1) << 4)) as u16
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Sid;

    #[test]
    fn frequency_pulse_width_and_control_read_back() {
        let mut sid = Sid::new();
        sid.write(0x00, 0x34);
        sid.write(0x01, 0x12);
        sid.write(0x02, 0xCD);
        sid.write(0x03, 0x0A);
        sid.write(0x04, 0x21);
        assert_eq!(sid.read(0x00), 0x34);
        assert_eq!(sid.read(0x01), 0x12);
        assert_eq!(sid.read(0x02), 0xCD);
        assert_eq!(sid.read(0x03), 0x0A);
        assert_eq!(sid.read(0x04), 0x21);
        sid.write(0x24, 0x55);
        assert_eq!(sid.read(0x04), 0x55);
    }

    #[test]
    fn a_gated_saw_reaches_sustain_and_sample_is_nonzero() {
        let mut sid = Sid::new();
        sid.set_clock_hz(1_000_000);
        sid.write(0x05, 0x00);
        sid.write(0x06, 0x80);
        sid.write(0x00, 0x00);
        sid.write(0x01, 0x10);
        sid.write(0x18, 0x0F);
        sid.write(0x04, 0x21);
        sid.tick(3_000);
        assert!(sid.voices[0].env > 0);
        sid.tick(10_000);
        assert_eq!(sid.voices[0].env, 8 * 17);
        assert_ne!(sid.sample(), 0);
    }

    #[test]
    fn clearing_gate_decays_to_silence_and_voice3_can_mute() {
        let mut sid = Sid::new();
        sid.set_clock_hz(1_000_000);
        sid.write(0x05, 0x00);
        sid.write(0x06, 0xF0);
        sid.write(0x01, 0x10);
        sid.write(0x18, 0x0F);
        sid.write(0x04, 0x21);
        sid.tick(5_000);
        assert_ne!(sid.sample(), 0);
        sid.write(0x04, 0x20);
        sid.tick(20_000);
        assert_eq!(sid.sample(), 0);

        sid.write(0x0E, 0x00);
        sid.write(0x0F, 0x10);
        sid.write(0x13, 0x00);
        sid.write(0x14, 0xF0);
        sid.write(0x18, 0x8F);
        sid.write(0x12, 0x21);
        sid.tick(5_000);
        assert_eq!(sid.sample(), 0);
        assert!(sid.read(0x1C) > 0);
        let first = sid.read(0x1B);
        sid.tick(200);
        let second = sid.read(0x1B);
        assert_ne!(first, second);
    }

    /// `clock_hz / 1000` ticks per ms, so each envelope step is an exact table ratio.
    const TABLE_CLOCK: u32 = 255_000;

    fn ticks_for(ms: u32) -> u32 {
        let period = (ms * (TABLE_CLOCK / 1000) / 255).max(1);
        255 * period
    }

    #[test]
    fn attack_follows_the_6581_millisecond_table() {
        let mut sid = Sid::new();
        sid.set_clock_hz(TABLE_CLOCK);
        // Attack index 0 = 2 ms, decay/release unused until peak.
        sid.write(0x05, 0x00);
        sid.write(0x06, 0xF0);
        sid.write(0x04, 0x01); // gate only
        let attack_ticks = ticks_for(2);
        sid.tick(attack_ticks - 1);
        assert!(sid.envelope(0) < 0xFF);
        sid.tick(1);
        assert_eq!(sid.envelope(0), 0xFF);

        // Attack index 1 = 8 ms is four times longer than 2 ms at this clock.
        let mut slow = Sid::new();
        slow.set_clock_hz(TABLE_CLOCK);
        slow.write(0x05, 0x10);
        slow.write(0x06, 0xF0);
        slow.write(0x04, 0x01);
        slow.tick(attack_ticks);
        assert!(slow.envelope(0) < 0xFF);
        slow.tick(ticks_for(8) - attack_ticks);
        assert_eq!(slow.envelope(0), 0xFF);
    }

    #[test]
    fn decay_and_release_follow_the_6581_millisecond_table() {
        let mut sid = Sid::new();
        sid.set_clock_hz(TABLE_CLOCK);
        // Fast attack (2 ms), decay index 0 = 6 ms, sustain 0, release index 0 = 6 ms.
        sid.write(0x05, 0x00);
        sid.write(0x06, 0x00);
        sid.write(0x04, 0x01);
        sid.tick(ticks_for(2));
        assert_eq!(sid.envelope(0), 0xFF);

        let decay_ticks = ticks_for(6);
        sid.tick(decay_ticks - 1);
        assert!(sid.envelope(0) > 0);
        sid.tick(1);
        assert_eq!(sid.envelope(0), 0);
        // Sustain holds at 0.
        sid.tick(1_000);
        assert_eq!(sid.envelope(0), 0);

        // Re-gate with sustain mid-level, then release.
        sid.write(0x06, 0x80); // sustain 8 → 136, release 6 ms
        sid.write(0x04, 0x00);
        sid.write(0x04, 0x01);
        sid.tick(ticks_for(2) + ticks_for(6));
        assert_eq!(sid.envelope(0), 8 * 17);
        sid.tick(10_000);
        assert_eq!(sid.envelope(0), 8 * 17);

        sid.write(0x04, 0x00);
        let from = u32::from(sid.envelope(0));
        let release_period = (6 * (TABLE_CLOCK / 1000) / 255).max(1);
        sid.tick(from * release_period - 1);
        assert!(sid.envelope(0) > 0);
        sid.tick(1);
        assert_eq!(sid.envelope(0), 0);
    }

    #[test]
    fn every_attack_index_scales_with_the_table() {
        // Spot-check a mid and a long attack against the published ms list.
        for &(index, ms) in &[(5u8, 56u32), (12u8, 1000u32)] {
            let mut sid = Sid::new();
            sid.set_clock_hz(TABLE_CLOCK);
            sid.write(0x05, index << 4);
            sid.write(0x06, 0xF0);
            sid.write(0x04, 0x01);
            sid.tick(ticks_for(ms) - 1);
            assert!(
                sid.envelope(0) < 0xFF,
                "attack {index} peaked early at {}",
                sid.envelope(0)
            );
            sid.tick(1);
            assert_eq!(sid.envelope(0), 0xFF, "attack {index}");
        }
    }
}
