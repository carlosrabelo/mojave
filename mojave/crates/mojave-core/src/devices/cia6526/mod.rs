//! MOS 6526 CIA. Ports, timers, TOD, and IRQ.

use crate::Device;

const REG_MASK: u16 = 0x0F;
const ICR_TA: u8 = 0x01;
const ICR_TB: u8 = 0x02;
const ICR_ALRM: u8 = 0x04;
const ICR_SP: u8 = 0x10;
const ICR_IR: u8 = 0x80;
const CRA_START: u8 = 0x01;
const CRA_PBON: u8 = 0x02;
const CRA_OUTMODE: u8 = 0x04;
const CRA_RUNMODE: u8 = 0x08;
const CRA_LOAD: u8 = 0x10;
const CRA_INMODE: u8 = 0x20;
const CRB_INMODE_MASK: u8 = 0x60;
const CRB_ALARM: u8 = 0x80;

/// Increment a BCD value. Returns `(next, carry)` when wrapping past `max_bcd`.
fn bcd_inc(value: u8, max_bcd: u8) -> (u8, bool) {
    let mut lo = value & 0x0F;
    let mut hi = (value >> 4) & 0x0F;
    lo = lo.wrapping_add(1);
    if lo > 9 {
        lo = 0;
        hi = hi.wrapping_add(1);
    }
    let next = (hi << 4) | lo;
    if next > max_bcd {
        (0, true)
    } else {
        (next, false)
    }
}

#[derive(Clone, Copy, Default)]
struct Timer {
    latch: u16,
    counter: u16,
    /// High byte latched by a low read until the matching high read.
    held_high: Option<u8>,
    /// PB6/PB7 output level when PBON is set.
    pb_out: bool,
    /// One-tick pulse remaining.
    pulse_ticks: u8,
}

impl Timer {
    fn stopped() -> Self {
        Self::default()
    }

    fn load(&mut self) {
        self.counter = self.latch;
    }
}

/// MOS 6526. Offsets are masked with `0x0F`.
#[derive(Clone)]
pub struct Cia6526 {
    pra: u8,
    prb: u8,
    ddra: u8,
    ddrb: u8,
    input_a: u8,
    input_b: u8,
    timer_a: Timer,
    timer_b: Timer,
    tod: [u8; 4],
    alarm: [u8; 4],
    sdr: u8,
    icr_data: u8,
    icr_mask: u8,
    cra: u8,
    crb: u8,
    tod_stopped: bool,
    tod_latched: Option<[u8; 4]>,
}

impl Cia6526 {
    /// Ports are inputs, timers stopped, IRQ down.
    pub fn new() -> Self {
        Self {
            pra: 0,
            prb: 0,
            ddra: 0,
            ddrb: 0,
            input_a: 0xFF,
            input_b: 0xFF,
            timer_a: Timer::stopped(),
            timer_b: Timer::stopped(),
            tod: [0; 4],
            alarm: [0; 4],
            sdr: 0,
            icr_data: 0,
            icr_mask: 0,
            cra: 0,
            crb: 0,
            tod_stopped: false,
            tod_latched: None,
        }
    }

    /// Store the external level on port A (`0`) or port B (`1`).
    pub fn set_input(&mut self, port: u8, value: u8) {
        match port {
            0 => self.input_a = value,
            1 => self.input_b = value,
            _ => {}
        }
    }

    /// Driven pin levels: latch bits where DDR is output, high where input.
    pub fn output_pins(&self, port: u8) -> u8 {
        match port {
            0 => self.pra | !self.ddra,
            1 => self.prb | !self.ddrb,
            _ => 0xFF,
        }
    }

    /// Count source for timer A (`0`) or timer B (`1`) when the control selects CNT.
    pub fn pulse_count(&mut self, which: u8) {
        match which {
            0 if self.cra & CRA_INMODE != 0 && self.cra & CRA_START != 0 => {
                self.step_timer_a();
            }
            1 => {
                let mode = self.crb & CRB_INMODE_MASK;
                if self.crb & CRA_START != 0 && mode == 0x20 {
                    self.step_timer_b(false);
                }
            }
            _ => {}
        }
    }

    /// Whether control A bit 7 selects the 50 Hz TOD rate for the machine.
    pub fn tod_50hz(&self) -> bool {
        self.cra & 0x80 != 0
    }

    /// Advance the TOD clock by one tick. No-op while halted after an hours write.
    pub fn pulse_tod(&mut self) {
        if self.tod_stopped {
            return;
        }
        let (tenths, carry) = bcd_inc(self.tod[0] & 0x0F, 0x09);
        self.tod[0] = tenths;
        if !carry {
            self.check_alarm();
            return;
        }
        let (seconds, carry) = bcd_inc(self.tod[1], 0x59);
        self.tod[1] = seconds;
        if !carry {
            self.check_alarm();
            return;
        }
        let (minutes, carry) = bcd_inc(self.tod[2], 0x59);
        self.tod[2] = minutes;
        if !carry {
            self.check_alarm();
            return;
        }
        let (hours, _) = bcd_inc(self.tod[3] & 0x3F, 0x23);
        self.tod[3] = (self.tod[3] & 0x80) | hours;
        self.check_alarm();
    }

    fn check_alarm(&mut self) {
        if self.tod == self.alarm {
            self.raise(ICR_ALRM);
        }
    }

    fn port_read(latch: u8, ddr: u8, input: u8) -> u8 {
        (latch & ddr) | (input & !ddr)
    }

    fn read_timer_low(timer: &mut Timer) -> u8 {
        timer.held_high = Some((timer.counter >> 8) as u8);
        timer.counter as u8
    }

    fn read_timer_high(timer: &mut Timer) -> u8 {
        if let Some(high) = timer.held_high.take() {
            high
        } else {
            (timer.counter >> 8) as u8
        }
    }

    fn write_timer_low(timer: &mut Timer, value: u8) {
        timer.latch = (timer.latch & 0xFF00) | u16::from(value);
    }

    fn write_timer_high(timer: &mut Timer, value: u8, running: bool) {
        timer.latch = (timer.latch & 0x00FF) | (u16::from(value) << 8);
        if !running {
            timer.load();
        }
    }

    fn raise(&mut self, bit: u8) {
        self.icr_data |= bit;
    }

    fn irq_pending(&self) -> bool {
        self.icr_data & self.icr_mask & 0x1F != 0
    }

    fn apply_force_load(&mut self) {
        if self.cra & CRA_LOAD != 0 {
            self.timer_a.load();
            self.cra &= !CRA_LOAD;
        }
        if self.crb & CRA_LOAD != 0 {
            self.timer_b.load();
            self.crb &= !CRA_LOAD;
        }
    }

    fn step_timer_a(&mut self) {
        if self.timer_a.counter == 0 {
            self.underflow_a();
            return;
        }
        self.timer_a.counter -= 1;
        if self.timer_a.counter == 0 {
            self.underflow_a();
        }
    }

    fn step_timer_b(&mut self, from_underflow_a: bool) {
        let mode = self.crb & CRB_INMODE_MASK;
        let allowed = match mode {
            0x00 => !from_underflow_a,
            0x20 => false, // CNT only via pulse_count
            0x40 => from_underflow_a,
            0x60 => from_underflow_a, // qualified CNT left to pulse path; underflow-A alone here
            _ => false,
        };
        if !allowed && mode != 0x40 && mode != 0x60 {
            return;
        }
        if mode == 0x00 && from_underflow_a {
            return;
        }
        if (mode == 0x40 || mode == 0x60) && !from_underflow_a {
            return;
        }
        if self.timer_b.counter == 0 {
            self.underflow_b();
            return;
        }
        self.timer_b.counter -= 1;
        if self.timer_b.counter == 0 {
            self.underflow_b();
        }
    }

    fn underflow_a(&mut self) {
        self.timer_a.load();
        self.raise(ICR_TA);
        if self.cra & CRA_RUNMODE != 0 {
            self.cra &= !CRA_START;
        }
        if self.cra & CRA_PBON != 0 {
            if self.cra & CRA_OUTMODE != 0 {
                self.timer_a.pb_out = !self.timer_a.pb_out;
            } else {
                self.timer_a.pb_out = true;
                self.timer_a.pulse_ticks = 1;
            }
        }
        let mode = self.crb & CRB_INMODE_MASK;
        if self.crb & CRA_START != 0 && (mode == 0x40 || mode == 0x60) {
            self.step_timer_b(true);
        }
    }

    fn underflow_b(&mut self) {
        self.timer_b.load();
        self.raise(ICR_TB);
        if self.crb & CRA_RUNMODE != 0 {
            self.crb &= !CRA_START;
        }
        if self.crb & CRA_PBON != 0 {
            if self.crb & CRA_OUTMODE != 0 {
                self.timer_b.pb_out = !self.timer_b.pb_out;
            } else {
                self.timer_b.pb_out = true;
                self.timer_b.pulse_ticks = 1;
            }
        }
    }

    fn prb_with_timer_outs(&self) -> u8 {
        let mut value = Self::port_read(self.prb, self.ddrb, self.input_b);
        if self.cra & CRA_PBON != 0 && self.ddrb & 0x40 != 0 {
            if self.timer_a.pb_out {
                value |= 0x40;
            } else {
                value &= !0x40;
            }
        }
        if self.crb & CRA_PBON != 0 && self.ddrb & 0x80 != 0 {
            if self.timer_b.pb_out {
                value |= 0x80;
            } else {
                value &= !0x80;
            }
        }
        value
    }
}

impl Default for Cia6526 {
    fn default() -> Self {
        Self::new()
    }
}

impl Device for Cia6526 {
    fn read(&mut self, address: u16) -> u8 {
        match usize::from(address & REG_MASK) {
            0x0 => Self::port_read(self.pra, self.ddra, self.input_a),
            0x1 => self.prb_with_timer_outs(),
            0x2 => self.ddra,
            0x3 => self.ddrb,
            0x4 => Self::read_timer_low(&mut self.timer_a),
            0x5 => Self::read_timer_high(&mut self.timer_a),
            0x6 => Self::read_timer_low(&mut self.timer_b),
            0x7 => Self::read_timer_high(&mut self.timer_b),
            0x8..=0xB => {
                let index = usize::from(address & REG_MASK) - 0x8;
                let tod = self.tod_latched.unwrap_or(self.tod);
                if index == 3 {
                    // Hours read freezes the TOD registers for a consistent snapshot.
                    self.tod_latched = Some(self.tod);
                } else if index == 0 {
                    // Tenths read releases the snapshot.
                    self.tod_latched = None;
                }
                tod[index]
            }
            0xC => self.sdr,
            0xD => {
                let mut value = self.icr_data & 0x1F;
                if self.irq_pending() {
                    value |= ICR_IR;
                }
                self.icr_data = 0;
                value
            }
            0xE => self.cra & !CRA_LOAD,
            0xF => self.crb & !CRA_LOAD,
            _ => 0,
        }
    }

    fn write(&mut self, address: u16, value: u8) {
        match usize::from(address & REG_MASK) {
            0x0 => self.pra = value,
            0x1 => self.prb = value,
            0x2 => self.ddra = value,
            0x3 => self.ddrb = value,
            0x4 => Self::write_timer_low(&mut self.timer_a, value),
            0x5 => {
                let running = self.cra & CRA_START != 0;
                Self::write_timer_high(&mut self.timer_a, value, running);
            }
            0x6 => Self::write_timer_low(&mut self.timer_b, value),
            0x7 => {
                let running = self.crb & CRA_START != 0;
                Self::write_timer_high(&mut self.timer_b, value, running);
            }
            0x8..=0xB => {
                let index = usize::from(address & REG_MASK) - 0x8;
                if self.crb & CRB_ALARM != 0 {
                    self.alarm[index] = value;
                    self.check_alarm();
                } else {
                    self.tod[index] = value;
                    // Hours write halts TOD until tenths are written.
                    if index == 3 {
                        self.tod_stopped = true;
                    } else if index == 0 {
                        self.tod_stopped = false;
                    }
                    self.check_alarm();
                }
            }
            0xC => {
                self.sdr = value;
                self.raise(ICR_SP);
            }
            0xD => {
                if value & ICR_IR != 0 {
                    self.icr_mask |= value & 0x1F;
                } else {
                    self.icr_mask &= !(value & 0x1F);
                }
            }
            0xE => {
                self.cra = value;
                self.apply_force_load();
            }
            0xF => {
                self.crb = value;
                self.apply_force_load();
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn tick(&mut self, cycles: u32) {
        for _ in 0..cycles {
            if self.timer_a.pulse_ticks > 0 {
                self.timer_a.pulse_ticks -= 1;
                if self.timer_a.pulse_ticks == 0 && self.cra & CRA_OUTMODE == 0 {
                    self.timer_a.pb_out = false;
                }
            }
            if self.timer_b.pulse_ticks > 0 {
                self.timer_b.pulse_ticks -= 1;
                if self.timer_b.pulse_ticks == 0 && self.crb & CRA_OUTMODE == 0 {
                    self.timer_b.pb_out = false;
                }
            }
            if self.cra & CRA_START != 0 && self.cra & CRA_INMODE == 0 {
                self.step_timer_a();
            }
            if self.crb & CRA_START != 0 && self.crb & CRB_INMODE_MASK == 0 {
                self.step_timer_b(false);
            }
        }
    }

    fn irq(&self) -> bool {
        self.irq_pending()
    }
}

#[cfg(test)]
mod tests {
    use crate::Device;

    use super::Cia6526;

    #[test]
    fn direction_selects_latch_or_input() {
        let mut cia = Cia6526::new();
        cia.write(0x2, 0xFF);
        cia.write(0x0, 0xA5);
        assert_eq!(cia.read(0x0), 0xA5);
        cia.write(0x2, 0x00);
        cia.set_input(0, 0x5A);
        assert_eq!(cia.read(0x0), 0x5A);
        cia.write(0x0, 0xFF);
        assert_eq!(cia.read(0x0), 0x5A);
    }

    #[test]
    fn a_timer_underflow_sets_irq_and_a_read_clears_it() {
        let mut cia = Cia6526::new();
        cia.write(0x4, 0x03);
        cia.write(0x5, 0x00);
        cia.write(0xD, 0x81); // mask timer A
        cia.write(0xE, 0x01); // start
        assert!(!cia.irq());
        cia.tick(2);
        assert!(!cia.irq());
        cia.tick(1);
        assert!(cia.irq());
        let icr = cia.read(0xD);
        assert_eq!(icr & 0x81, 0x81);
        assert!(!cia.irq());
        assert_eq!(cia.read(0x4), 0x03);
        assert_eq!(cia.read(0x5), 0x00);
    }

    #[test]
    fn one_shot_clears_start_and_force_load_reloads() {
        let mut cia = Cia6526::new();
        cia.write(0x4, 0x02);
        cia.write(0x5, 0x00);
        cia.write(0xD, 0x81);
        cia.write(0xE, 0x09); // start + one-shot
        cia.tick(2);
        assert!(cia.irq());
        assert_eq!(cia.read(0xE) & 0x01, 0);
        cia.write(0x4, 0x10);
        cia.write(0x5, 0x00);
        cia.write(0xE, 0x10); // force load while stopped
        assert_eq!(cia.read(0x4), 0x10);
    }

    #[test]
    fn timer_high_read_matches_the_held_low_snapshot() {
        let mut cia = Cia6526::new();
        cia.write(0x4, 0x00);
        cia.write(0x5, 0x02);
        cia.write(0xE, 0x01);
        cia.tick(1);
        let low = cia.read(0x4);
        cia.tick(5);
        let high = cia.read(0x5);
        assert_eq!(low, 0xFF);
        assert_eq!(high, 0x01);
    }

    #[test]
    fn pulse_tod_advances_bcd_and_alarm_sets_bit_2() {
        let mut cia = Cia6526::new();
        cia.write(0xF, 0x80); // alarm writes
        cia.write(0x8, 0x01);
        cia.write(0x9, 0x00);
        cia.write(0xA, 0x00);
        cia.write(0xB, 0x00);
        cia.write(0xF, 0x00);
        cia.write(0xD, 0x84); // mask alarm
        assert!(!cia.irq());
        cia.pulse_tod();
        assert_eq!(cia.read(0x8), 0x01);
        assert!(cia.irq());
        let icr = cia.read(0xD);
        assert_eq!(icr & 0x84, 0x84);
        assert!(!cia.irq());
    }

    #[test]
    fn pulse_tod_carries_tenths_into_seconds() {
        let mut cia = Cia6526::new();
        cia.write(0x8, 0x09);
        cia.write(0x9, 0x59);
        cia.write(0xA, 0x00);
        cia.write(0xB, 0x00);
        // hours write halted the clock; writing tenths restarts it
        cia.write(0x8, 0x09);
        cia.pulse_tod();
        assert_eq!(cia.read(0x8), 0x00);
        assert_eq!(cia.read(0x9), 0x00);
        assert_eq!(cia.read(0xA), 0x01);
    }

    #[test]
    fn hours_write_halts_tod_until_tenths() {
        let mut cia = Cia6526::new();
        cia.write(0xB, 0x01);
        cia.pulse_tod();
        assert_eq!(cia.read(0x8), 0x00);
        cia.write(0x8, 0x00);
        cia.pulse_tod();
        assert_eq!(cia.read(0x8), 0x01);
    }
}
