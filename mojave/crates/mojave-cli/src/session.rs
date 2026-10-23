//! Run a machine until it halts, polling the virtual TTY without blocking.
//!
//! TX bytes go to the host stdout. Stdin bytes that are already waiting go to RX.

use std::io::Write;
use std::os::fd::AsRawFd;

use mojave_core::{Cpu, Machine, Tty};

const POLLIN: i16 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut PollFd, nfds: usize, timeout: i32) -> i32;
    fn read(fd: i32, buf: *mut u8, count: usize) -> isize;
}

/// Repeat `Machine::step` until the CPU is halted or `budget` cycles are spent.
///
/// A budget of `0` stops only on halt. After every step, pending TX bytes are
/// written to `stdout` and stdin bytes already available are pushed into RX.
/// Returns the guest cycles the steps consumed.
pub fn run_until_halt<C: Cpu>(
    machine: &mut Machine<C>,
    tty: &Tty,
    budget: u32,
    stdin: &impl AsRawFd,
    stdout: &mut impl Write,
) -> std::io::Result<u64> {
    let mut spent = 0u64;
    let limit = u64::from(budget);
    loop {
        if machine.cpu().halted() {
            break;
        }
        if budget != 0 && spent >= limit {
            break;
        }
        let cycles = machine.step();
        spent += u64::from(cycles);
        drain_tx(tty, stdout)?;
        pull_stdin(stdin, tty);
    }
    Ok(spent)
}

fn drain_tx(tty: &Tty, stdout: &mut impl Write) -> std::io::Result<()> {
    while let Some(byte) = tty.pop_tx() {
        stdout.write_all(&[byte])?;
    }
    stdout.flush()
}

fn pull_stdin(stdin: &impl AsRawFd, tty: &Tty) {
    let fd = stdin.as_raw_fd();
    let mut buf = [0u8; 256];
    while readable(fd) {
        // SAFETY: `fd` is open for the call, and `buf` is a writable 256-byte buffer.
        let count = unsafe { read(fd, buf.as_mut_ptr(), buf.len()) };
        if count <= 0 {
            break;
        }
        for byte in &buf[..count as usize] {
            let _accepted = tty.push_rx(*byte);
        }
    }
}

fn readable(fd: i32) -> bool {
    let mut poll_fd = PollFd {
        fd,
        events: POLLIN,
        revents: 0,
    };
    // SAFETY: `poll_fd` is a valid pollfd and the timeout is zero, so this does not block.
    let ready = unsafe { poll(&mut poll_fd, 1, 0) };
    ready > 0 && (poll_fd.revents & POLLIN) != 0
}

#[cfg(test)]
mod tests {
    use std::io::{Write, pipe};

    use mojave_core::{Cpu, Machine, SharedBus, Tty};

    use super::run_until_halt;

    struct Guest {
        bus: Option<SharedBus>,
        steps: u32,
        halt_at: u32,
        cycles: u32,
    }

    impl Cpu for Guest {
        fn step(&mut self) -> u32 {
            let bus = self.bus.clone().expect("bus installed");
            bus.borrow_mut().write(0, 0x41 + self.steps as u8);
            self.steps += 1;
            self.cycles
        }

        fn halted(&self) -> bool {
            self.steps >= self.halt_at
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    fn machine(halt_at: u32, cycles: u32) -> (Machine<Guest>, Tty) {
        let tty = Tty::new();
        let mut machine = Machine::new(Guest {
            bus: None,
            steps: 0,
            halt_at,
            cycles,
        });
        machine.attach_device(0x0000, 0x0002, tty.clone()).unwrap();
        (machine, tty)
    }

    #[test]
    fn run_until_halt_stops_on_halt_and_flushes_tx() {
        let (mut machine, tty) = machine(3, 5);
        let (stdin, _write) = pipe().unwrap();
        let mut stdout = Vec::new();
        let spent = run_until_halt(&mut machine, &tty, 0, &stdin, &mut stdout).unwrap();
        assert!(machine.cpu().halted());
        assert_eq!(spent, 15);
        assert_eq!(stdout, [0x41, 0x42, 0x43]);
    }

    #[test]
    fn a_cycle_budget_stops_once_it_is_spent() {
        let (mut machine, tty) = machine(u32::MAX, 2);
        let (stdin, _write) = pipe().unwrap();
        let mut stdout = Vec::new();
        let spent = run_until_halt(&mut machine, &tty, 4, &stdin, &mut stdout).unwrap();
        assert!(!machine.cpu().halted());
        assert_eq!(machine.cpu().steps, 2);
        assert_eq!(spent, 4);
        assert_eq!(stdout, [0x41, 0x42]);
    }

    #[test]
    fn available_stdin_bytes_enter_rx_without_blocking() {
        let (mut idle, idle_tty) = machine(1, 2);
        let (empty, _write) = pipe().unwrap();
        let mut stdout = Vec::new();
        run_until_halt(&mut idle, &idle_tty, 0, &empty, &mut stdout).unwrap();
        assert_eq!(idle.bus().borrow_mut().read(0), 0);

        let (mut machine, tty) = machine(1, 2);
        let (stdin, mut write) = pipe().unwrap();
        write.write_all(&[0x11, 0x22]).unwrap();
        let mut stdout = Vec::new();
        run_until_halt(&mut machine, &tty, 0, &stdin, &mut stdout).unwrap();
        assert_eq!(stdout, [0x41]);
        assert_eq!(machine.bus().borrow_mut().read(0), 0x11);
        assert_eq!(machine.bus().borrow_mut().read(0), 0x22);
        assert_eq!(machine.bus().borrow_mut().read(0), 0);
    }
}
