//! Guest-clock pacing.
//!
//! `0` Hz does not sleep. Any other rate sleeps so the cycles since `reset`
//! match wall time. The default frame is 60 Hz.

use std::thread;
use std::time::{Duration, Instant};

/// Frames per second used when a caller does not name another rate.
pub const DEFAULT_FRAME_HZ: u32 = 60;

/// Paces a run to `guest_cpu_clock_hz`.
pub struct Clock {
    hz: u32,
    cycles: u64,
    started: Instant,
}

impl Clock {
    /// Start the epoch now. `guest_cpu_clock_hz` of `0` is unlimited.
    pub fn new(guest_cpu_clock_hz: u32) -> Self {
        Self {
            hz: guest_cpu_clock_hz,
            cycles: 0,
            started: Instant::now(),
        }
    }

    /// Clear the cycle count and start the epoch again.
    pub fn reset(&mut self) {
        self.cycles = 0;
        self.started = Instant::now();
    }

    /// Guest cycles in one frame. Integer division. A `frame_hz` of `0` yields `0`.
    pub fn cycles_per_frame(&self, frame_hz: u32) -> u32 {
        if frame_hz == 0 {
            return 0;
        }
        self.hz / frame_hz
    }

    /// Account `cycles` and sleep until wall time catches the guest clock.
    ///
    /// An unlimited clock returns without sleeping. A run that is already
    /// behind the guest clock returns without sleeping.
    pub fn pace(&mut self, cycles: u32) {
        self.pace_while(cycles, || false);
    }

    /// Like [`Self::pace`], but wakes about every 2 ms so `wait` can run.
    ///
    /// `wait` returning true ends the sleep early. The cycles are still
    /// accounted.
    pub fn pace_while(&mut self, cycles: u32, mut wait: impl FnMut() -> bool) {
        self.cycles += u64::from(cycles);
        if self.hz == 0 {
            return;
        }
        loop {
            let target = target_elapsed(self.cycles, self.hz);
            let elapsed = self.started.elapsed();
            let Some(delay) = target.checked_sub(elapsed) else {
                return;
            };
            if wait() {
                return;
            }
            thread::sleep(delay.min(Duration::from_millis(2)));
        }
    }
}

fn target_elapsed(cycles: u64, hz: u32) -> Duration {
    let nanos = u128::from(cycles).saturating_mul(1_000_000_000) / u128::from(hz);
    match u64::try_from(nanos) {
        Ok(nanos) => Duration::from_nanos(nanos),
        Err(_) => Duration::MAX,
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::Clock;

    #[test]
    fn pace_while_stops_when_wait_returns_true() {
        let mut clock = Clock::new(1_000_000);
        let started = Instant::now();
        clock.pace_while(1_000_000, || true);
        assert!(started.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn pace_on_a_zero_hz_clock_does_not_sleep() {
        let mut clock = Clock::new(0);
        let started = Instant::now();
        clock.pace(u32::MAX);
        clock.pace(u32::MAX);
        clock.reset();
        clock.pace(u32::MAX);
        assert!(started.elapsed() < Duration::from_millis(50));
    }

    #[test]
    fn cycles_per_frame_at_60_hz_is_integer_division() {
        assert_eq!(Clock::new(0).cycles_per_frame(60), 0);
        assert_eq!(Clock::new(4_000_000).cycles_per_frame(60), 66_666);
        assert_eq!(Clock::new(1_000_000).cycles_per_frame(60), 16_666);
        assert_eq!(Clock::new(1_193_182).cycles_per_frame(60), 19_886);
        assert_eq!(Clock::new(59).cycles_per_frame(60), 0);
        assert_eq!(Clock::new(100).cycles_per_frame(0), 0);
    }
}
