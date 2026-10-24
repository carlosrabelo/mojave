//! One guest frame.
//!
//! `step_for_frame` runs instructions until the frame budget is spent or the
//! caller asks to stop. A halted CPU still steps, so a pending interrupt can
//! resume it. `refresh` runs once after those steps, then pacing runs once.

use mojave_core::{Cpu, Machine};

use crate::Clock;

/// Run one frame at `frame_hz`.
///
/// Returns the guest cycles accounted for this frame. `stop` ends the frame
/// before the next instruction. A halted CPU does not end it: `step` still
/// runs so a pending interrupt can resume it. After the steps, `refresh` runs
/// once, including when the CPU is halted.
pub fn step_for_frame<C: Cpu>(
    machine: &mut Machine<C>,
    clock: &mut Clock,
    frame_hz: u32,
    mut stop: impl FnMut() -> bool,
) -> u32 {
    let budget = clock.cycles_per_frame(frame_hz);
    let mut spent = 0;
    while spent < budget {
        if stop() {
            break;
        }
        spent = spent.saturating_add(machine.step());
    }
    machine.refresh();
    clock.pace(spent);
    spent
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use mojave_core::{Cpu, Device, Machine, SharedBus};

    use super::step_for_frame;
    use crate::Clock;

    struct Guest {
        bus: Option<SharedBus>,
        left: u32,
        each: u32,
    }

    impl Cpu for Guest {
        fn step(&mut self) -> u32 {
            if self.left > 0 {
                self.left -= 1;
            }
            self.each
        }

        fn halted(&self) -> bool {
            self.left == 0
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Probe {
        ticks: Rc<RefCell<Vec<u32>>>,
    }

    impl Device for Probe {
        fn read(&mut self, _address: u16) -> u8 {
            0
        }

        fn write(&mut self, _address: u16, _value: u8) {}

        fn tick(&mut self, cycles: u32) {
            self.ticks.borrow_mut().push(cycles);
        }
    }

    fn machine(left: u32, each: u32) -> (Machine<Guest>, Rc<RefCell<Vec<u32>>>) {
        let ticks = Rc::new(RefCell::new(Vec::new()));
        let mut machine = Machine::new(Guest {
            bus: None,
            left,
            each,
        });
        machine.add_owned_device(Probe {
            ticks: Rc::clone(&ticks),
        });
        (machine, ticks)
    }

    #[test]
    fn a_halted_cpu_ticks_the_rest_of_the_frame() {
        let (mut machine, ticks) = machine(0, 4);
        let mut clock = Clock::new(1_000_000_000);
        let spent = step_for_frame(&mut machine, &mut clock, 1_000_000_000, || false);
        assert_eq!(spent, 4);
        assert_eq!(ticks.borrow().as_slice(), &[4]);
    }

    #[test]
    fn a_halt_mid_frame_keeps_stepping() {
        let (mut machine, ticks) = machine(1, 4);
        let mut clock = Clock::new(10_000_000);
        let spent = step_for_frame(&mut machine, &mut clock, 1_000_000, || false);
        assert_eq!(spent, 12);
        assert_eq!(ticks.borrow().as_slice(), &[4, 4, 4]);
    }

    #[test]
    fn stop_ends_the_frame_before_the_next_instruction() {
        let (mut machine, ticks) = machine(0, 4);
        let mut clock = Clock::new(1_000_000_000);
        let spent = step_for_frame(&mut machine, &mut clock, 1_000_000_000, || true);
        assert_eq!(spent, 0);
        assert!(ticks.borrow().is_empty());
    }

    struct Painter {
        calls: Rc<RefCell<u32>>,
    }

    impl mojave_core::Video for Painter {
        fn refresh(&mut self, _bus: &SharedBus, screen: &mut mojave_core::Framebuffer) {
            *self.calls.borrow_mut() += 1;
            screen.set_pixel(0, 0, 0xFF00_00AA);
        }
    }

    #[test]
    fn a_halted_frame_refreshes_once_and_the_video_device_can_change_a_pixel() {
        let (mut halted, _ticks) = machine(0, 4);
        let mut registry = mojave_core::ScreenRegistry::new();
        halted.request_screen(&mut registry, Some("main"), 8, 8);
        let calls = Rc::new(RefCell::new(0));
        halted.set_video(Painter {
            calls: Rc::clone(&calls),
        });
        let mut clock = Clock::new(1_000_000_000);
        let spent = step_for_frame(&mut halted, &mut clock, 1_000_000_000, || false);
        assert_eq!(spent, 4);
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(
            halted.screen().unwrap().borrow().get_pixel(0, 0),
            0xFF00_00AA
        );

        let (mut bare, _) = machine(0, 4);
        bare.refresh();
        let mut registry = mojave_core::ScreenRegistry::new();
        bare.request_screen(&mut registry, Some("main"), 4, 4);
        bare.refresh();
        assert_eq!(bare.screen().unwrap().borrow().get_pixel(0, 0), 0xFF00_0000);
    }

    struct WaitInt {
        bus: Option<SharedBus>,
        halted: bool,
        int_line: bool,
    }

    impl Cpu for WaitInt {
        fn step(&mut self) -> u32 {
            if self.int_line {
                self.halted = false;
                return 13;
            }
            4
        }

        fn halted(&self) -> bool {
            self.halted
        }

        fn set_int(&mut self, active: bool) {
            self.int_line = active;
        }

        fn int_line(&self) -> bool {
            self.int_line
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    struct Pulse {
        elapsed: u32,
        line: bool,
    }

    impl Device for Pulse {
        fn read(&mut self, _address: u16) -> u8 {
            0
        }

        fn write(&mut self, _address: u16, _value: u8) {}

        fn tick(&mut self, cycles: u32) {
            self.elapsed = self.elapsed.saturating_add(cycles);
            self.line = self.elapsed >= 8;
        }

        fn irq(&self) -> bool {
            self.line
        }
    }

    #[test]
    fn a_halted_cpu_accepts_int_in_the_same_frame() {
        let mut machine = Machine::new(WaitInt {
            bus: None,
            halted: true,
            int_line: false,
        });
        machine.add_owned_device(Pulse {
            elapsed: 0,
            line: false,
        });
        let mut clock = Clock::new(1_000_000);
        let spent = step_for_frame(&mut machine, &mut clock, 50, || false);
        assert!(spent >= 8);
        assert!(!machine.cpu().halted());
    }

    #[test]
    fn a_zero_hz_clock_accounts_an_empty_frame_without_sleeping() {
        let (mut machine, ticks) = machine(0, 4);
        let mut clock = Clock::new(0);
        let started = Instant::now();
        let spent = step_for_frame(&mut machine, &mut clock, 60, || false);
        assert_eq!(spent, 0);
        assert!(ticks.borrow().is_empty());
        assert!(started.elapsed() < Duration::from_millis(50));
    }
}
