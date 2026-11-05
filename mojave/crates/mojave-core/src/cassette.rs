//! EAR input, MIC output, and the cassette transport.

use std::cell::RefCell;
use std::rc::Rc;

use crate::Device;

/// The bit the guest writes to MIC.
const MIC_BIT: u8 = 0x01;

const HEADER: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Paused,
    Playing,
    Recording,
}

struct Levels {
    ear: bool,
    mic: bool,
    mode: Mode,
    /// Packed EAR samples (bit 7 of byte 0 is sample 0).
    payload: Vec<u8>,
    sample_count: u32,
    sample_rate_hz: u32,
    position: u32,
    cycle_accum: u32,
    cycles_per_sample: u32,
    guest_cpu_clock_hz: u32,
    /// True while an image is bound (including a zero-length recording).
    attached: bool,
}

impl Levels {
    fn idle() -> Self {
        Self {
            ear: true,
            mic: false,
            mode: Mode::Paused,
            payload: Vec::new(),
            sample_count: 0,
            sample_rate_hz: 0,
            position: 0,
            cycle_accum: 0,
            cycles_per_sample: 1,
            guest_cpu_clock_hz: 0,
            attached: false,
        }
    }

    fn set_cycles_per_sample(&mut self) {
        let rate = self.sample_rate_hz.max(1);
        let clock = self.guest_cpu_clock_hz;
        let period = if clock == 0 { 1 } else { clock / rate };
        self.cycles_per_sample = period.max(1);
    }

    fn sample(&self, index: u32) -> bool {
        let i = index as usize;
        let byte = self.payload.get(i / 8).copied().unwrap_or(0);
        byte & (1 << (7 - (i % 8))) != 0
    }

    fn push_sample(&mut self, level: bool) {
        let i = self.sample_count as usize;
        if i / 8 >= self.payload.len() {
            self.payload.push(0);
        }
        if level {
            self.payload[i / 8] |= 1 << (7 - (i % 8));
        }
        self.sample_count += 1;
        self.position = self.sample_count;
    }

    fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER + self.payload.len());
        bytes.extend_from_slice(b"MJCS");
        bytes.push(1);
        bytes.extend_from_slice(&[0, 0, 0]);
        bytes.extend_from_slice(&self.sample_count.to_le_bytes());
        bytes.extend_from_slice(&self.sample_rate_hz.to_le_bytes());
        let payload_len = (self.sample_count as usize).div_ceil(8);
        bytes.extend_from_slice(&self.payload[..payload_len.min(self.payload.len())]);
        while bytes.len() < HEADER + payload_len {
            bytes.push(0);
        }
        bytes
    }
}

/// Idle EAR is high. Play feeds samples into EAR. Record samples MIC.
#[derive(Clone)]
pub struct Cassette {
    levels: Rc<RefCell<Levels>>,
}

impl Cassette {
    /// EAR high, MIC low, no image.
    pub fn new() -> Self {
        Self {
            levels: Rc::new(RefCell::new(Levels::idle())),
        }
    }

    /// EAR input. Idle is high.
    pub fn ear(&self) -> bool {
        self.levels.borrow().ear
    }

    /// MIC output stored from the last guest write.
    pub fn mic(&self) -> bool {
        self.levels.borrow().mic
    }

    /// Store MIC from bit 0 of `value`. EAR does not change.
    pub fn write(&self, value: u8) {
        self.levels.borrow_mut().mic = value & MIC_BIT != 0;
    }

    /// Guest clock used to size one sample period.
    pub fn set_guest_cpu_clock_hz(&self, hz: u32) {
        let mut levels = self.levels.borrow_mut();
        levels.guest_cpu_clock_hz = hz;
        if levels.sample_rate_hz > 0 {
            levels.set_cycles_per_sample();
        }
    }

    /// Bind a validated version-1 image. Position is 0. Transport is paused. EAR is idle.
    pub fn load_image(&self, bytes: &[u8]) -> Result<(), &'static str> {
        if bytes.len() < HEADER {
            return Err("short");
        }
        if &bytes[0..4] != b"MJCS" || bytes[4] != 1 || bytes[5..8] != [0, 0, 0] {
            return Err("header");
        }
        let sample_count = u32::from_le_bytes(bytes[8..12].try_into().expect("4 bytes"));
        let sample_rate = u32::from_le_bytes(bytes[12..16].try_into().expect("4 bytes"));
        if sample_rate == 0 {
            return Err("rate");
        }
        let payload_len = (sample_count as usize).div_ceil(8);
        if bytes.len() < HEADER + payload_len {
            return Err("payload");
        }
        let mut levels = self.levels.borrow_mut();
        levels.payload = bytes[HEADER..HEADER + payload_len].to_vec();
        levels.sample_count = sample_count;
        levels.sample_rate_hz = sample_rate;
        levels.position = 0;
        levels.cycle_accum = 0;
        levels.mode = Mode::Paused;
        levels.attached = true;
        levels.ear = true;
        levels.set_cycles_per_sample();
        Ok(())
    }

    /// Drop the image. EAR returns to idle. Transport is paused.
    pub fn eject(&self) {
        let clock = self.levels.borrow().guest_cpu_clock_hz;
        let mic = self.levels.borrow().mic;
        *self.levels.borrow_mut() = Levels {
            mic,
            guest_cpu_clock_hz: clock,
            ..Levels::idle()
        };
    }

    /// Packed image bytes for the bound cassette, when attached.
    pub fn image_bytes(&self) -> Option<Vec<u8>> {
        let levels = self.levels.borrow();
        if !levels.attached {
            return None;
        }
        Some(levels.encode())
    }

    /// Next sample index. `0 ..= sample_count`.
    pub fn position(&self) -> u32 {
        self.levels.borrow().position
    }

    /// True while an image is bound.
    pub fn attached(&self) -> bool {
        self.levels.borrow().attached
    }

    /// Start or keep playing. Empty slot fails.
    pub fn play(&self) -> Result<(), &'static str> {
        let mut levels = self.levels.borrow_mut();
        if !levels.attached {
            return Err("empty");
        }
        if levels.mode == Mode::Recording {
            return Err("recording");
        }
        levels.mode = Mode::Playing;
        levels.cycle_accum = 0;
        Ok(())
    }

    /// Stop advancing. Ends a recording and restores idle EAR.
    pub fn pause(&self) -> Result<(), &'static str> {
        let mut levels = self.levels.borrow_mut();
        if !levels.attached {
            return Err("empty");
        }
        if levels.mode == Mode::Recording {
            levels.mode = Mode::Paused;
            levels.cycle_accum = 0;
            levels.ear = true;
            return Ok(());
        }
        levels.mode = Mode::Paused;
        levels.cycle_accum = 0;
        Ok(())
    }

    /// Position becomes 0. Play-or-pause is unchanged.
    pub fn rewind(&self) -> Result<(), &'static str> {
        let mut levels = self.levels.borrow_mut();
        if !levels.attached {
            return Err("empty");
        }
        if levels.mode == Mode::Recording {
            return Err("recording");
        }
        levels.position = 0;
        levels.cycle_accum = 0;
        Ok(())
    }

    /// Replace the image with a new empty recording at `sample_rate_hz`.
    pub fn record(&self, sample_rate_hz: u32) -> Result<(), &'static str> {
        if sample_rate_hz == 0 {
            return Err("rate");
        }
        let mut levels = self.levels.borrow_mut();
        if levels.mode == Mode::Recording {
            return Ok(());
        }
        levels.payload.clear();
        levels.sample_count = 0;
        levels.sample_rate_hz = sample_rate_hz;
        levels.position = 0;
        levels.cycle_accum = 0;
        levels.mode = Mode::Recording;
        levels.attached = true;
        levels.ear = true;
        levels.set_cycles_per_sample();
        Ok(())
    }

    /// EAR high, MIC low, image cleared.
    pub fn reset(&self) {
        let clock = self.levels.borrow().guest_cpu_clock_hz;
        *self.levels.borrow_mut() = Levels {
            guest_cpu_clock_hz: clock,
            ..Levels::idle()
        };
    }

    /// Advance the transport by `cycles` guest CPU cycles.
    pub fn tick(&self, cycles: u32) {
        let mut levels = self.levels.borrow_mut();
        match levels.mode {
            Mode::Paused => {}
            Mode::Playing => {
                if levels.sample_count == 0 {
                    return;
                }
                levels.cycle_accum = levels.cycle_accum.saturating_add(cycles);
                while levels.cycle_accum >= levels.cycles_per_sample {
                    levels.cycle_accum -= levels.cycles_per_sample;
                    if levels.position >= levels.sample_count {
                        break;
                    }
                    let index = levels.position;
                    levels.ear = levels.sample(index);
                    levels.position = index + 1;
                }
            }
            Mode::Recording => {
                levels.cycle_accum = levels.cycle_accum.saturating_add(cycles);
                while levels.cycle_accum >= levels.cycles_per_sample {
                    levels.cycle_accum -= levels.cycles_per_sample;
                    let mic = levels.mic;
                    levels.push_sample(mic);
                }
            }
        }
    }
}

impl Default for Cassette {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Cassette {
    fn read(&mut self, _address: u16) -> u8 {
        0
    }

    fn write(&mut self, _address: u16, _value: u8) {}

    fn reset(&mut self) {
        Cassette::reset(self);
    }

    fn tick(&mut self, cycles: u32) {
        Cassette::tick(self, cycles);
    }
}

#[cfg(test)]
mod tests {
    use super::Cassette;

    fn image(sample_count: u32, sample_rate: u32, payload: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"MJCS");
        bytes.push(1);
        bytes.extend_from_slice(&[0, 0, 0]);
        bytes.extend_from_slice(&sample_count.to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn idle_ear_is_high_and_a_write_stores_mic() {
        let tape = Cassette::new();
        assert!(tape.ear());
        assert!(!tape.mic());
        tape.write(0x01);
        assert!(tape.mic());
        assert!(tape.ear());
        tape.write(0x00);
        assert!(!tape.mic());
        assert!(tape.ear());
        tape.write(0x01);
        tape.reset();
        assert!(tape.ear());
        assert!(!tape.mic());
    }

    #[test]
    fn play_pause_rewind_presents_bits_in_order() {
        // Samples: 1, 0, 1, 0 at 1 Hz with a 1 Hz guest clock → one cycle per sample.
        let tape = Cassette::new();
        tape.set_guest_cpu_clock_hz(1);
        tape.load_image(&image(4, 1, &[0b1010_0000])).unwrap();
        assert!(tape.ear());
        tape.play().unwrap();
        tape.tick(1);
        assert!(tape.ear());
        assert_eq!(tape.position(), 1);
        tape.tick(1);
        assert!(!tape.ear());
        assert_eq!(tape.position(), 2);
        tape.pause().unwrap();
        tape.tick(10);
        assert!(!tape.ear());
        assert_eq!(tape.position(), 2);
        tape.rewind().unwrap();
        assert_eq!(tape.position(), 0);
        assert!(!tape.ear());
        tape.play().unwrap();
        tape.tick(1);
        assert!(tape.ear());
        tape.eject();
        assert!(tape.ear());
        assert!(!tape.attached());
    }

    #[test]
    fn record_then_pause_builds_a_playable_image() {
        let tape = Cassette::new();
        tape.set_guest_cpu_clock_hz(2);
        tape.record(1).unwrap();
        tape.write(0x01);
        tape.tick(2);
        tape.write(0x00);
        tape.tick(2);
        tape.pause().unwrap();
        assert!(tape.ear());
        let bytes = tape.image_bytes().unwrap();
        tape.load_image(&bytes).unwrap();
        tape.play().unwrap();
        tape.tick(2);
        assert!(tape.ear());
        tape.tick(2);
        assert!(!tape.ear());
    }
}
