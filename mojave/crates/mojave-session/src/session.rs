//! Run a machine until it halts, polling the virtual TTY without blocking.
//!
//! TX bytes go to the host stdout. Stdin bytes that are already waiting go to RX.

use std::io::Write;
use std::os::fd::AsRawFd;

use mojave_core::{Cpu, Machine, Tty};

use crate::host::{
    claim_terminal, install_host_signals, release_terminal, take_host_break, take_host_quit,
};
use crate::{Contract, LoadError, Roms, apply_load_bins_for};

/// A load failed before the CPU ran, or the host stdout could not be written.
#[derive(Debug)]
pub enum SessionError {
    /// One `--load-bin` could not be applied. No instruction has run.
    Load(LoadError),
    /// Draining the TTY to stdout failed.
    Io(std::io::Error),
}

impl std::fmt::Display for SessionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Load(err) => write!(f, "{err}"),
            Self::Io(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for SessionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Load(err) => Some(err),
            Self::Io(err) => Some(err),
        }
    }
}

/// Images to install before the CPU runs.
pub struct Loads<'a> {
    pub args: &'a [&'a str],
    pub roms: &'a Roms,
    pub contract: &'a Contract,
}

/// Apply every load, reset the machine, then run until halt.
///
/// The CPU does not step until every load has been installed. A failed load
/// leaves the CPU unstarted. Reset after the loads so a 6502 reads `0xFFFC`.
pub fn run_loaded<C: Cpu>(
    machine: &mut Machine<C>,
    loads: &Loads<'_>,
    tty: &Tty,
    budget: u32,
    stdin: &impl AsRawFd,
    stdout: &mut impl Write,
) -> Result<u64, SessionError> {
    let bus = machine.bus();
    apply_load_bins_for(
        &mut bus.borrow_mut(),
        loads.args,
        loads.roms,
        loads.contract,
    )
    .map_err(SessionError::Load)?;
    machine.reset();
    run_until_halt(machine, tty, budget, stdin, stdout).map_err(SessionError::Io)
}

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
/// A budget of `0` stops only on halt or a host quit (Ctrl+\). SIGINT (Ctrl+C)
/// raises TTY break; it does not end the process. Before the first step and
/// after every step, pending TX bytes are written to `stdout` and stdin bytes
/// already available are pushed into RX.
/// Returns the guest cycles the steps consumed.
pub fn run_until_halt<C: Cpu>(
    machine: &mut Machine<C>,
    tty: &Tty,
    budget: u32,
    stdin: &impl AsRawFd,
    stdout: &mut impl Write,
) -> std::io::Result<u64> {
    install_host_signals();
    let fd = stdin.as_raw_fd();
    claim_terminal(fd);
    struct Restore(i32);
    impl Drop for Restore {
        fn drop(&mut self) {
            release_terminal(self.0);
        }
    }
    let _restore = Restore(fd);
    let mut spent = 0u64;
    let limit = u64::from(budget);
    drain_tx(tty, stdout)?;
    pull_stdin(stdin, tty);
    loop {
        if take_host_quit() {
            break;
        }
        if take_host_break() {
            tty.raise_break();
        }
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
    loop {
        let free = tty.rx_free();
        if free == 0 || !readable(fd) {
            break;
        }
        let want = free.min(buf.len());
        // SAFETY: `fd` is open for the call, and `buf` is a writable 256-byte buffer.
        let count = unsafe { read(fd, buf.as_mut_ptr(), want) };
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
    fn the_headless_run_uses_the_tty_and_requests_no_screen() {
        let (mut machine, tty) = machine(1, 2);
        assert!(machine.screen().is_none());
        let (stdin, mut write) = pipe().unwrap();
        write.write_all(&[0x7A]).unwrap();
        let mut stdout = Vec::new();
        run_until_halt(&mut machine, &tty, 0, &stdin, &mut stdout).unwrap();
        assert!(machine.screen().is_none());
        assert_eq!(stdout, [0x41]);
        assert_eq!(machine.bus().borrow_mut().read(0), 0x7A);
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

    #[test]
    fn a_stdin_longer_than_rx_is_not_dropped() {
        struct Drain {
            bus: Option<SharedBus>,
            got: Vec<u8>,
        }

        impl Cpu for Drain {
            fn step(&mut self) -> u32 {
                let bus = self.bus.clone().expect("bus");
                self.got.push(bus.borrow_mut().read(0));
                1
            }

            fn halted(&self) -> bool {
                self.got.len() >= 300
            }

            fn bus_slot(&mut self) -> &mut Option<SharedBus> {
                &mut self.bus
            }
        }

        let tty = Tty::new();
        let mut machine = Machine::new(Drain {
            bus: None,
            got: Vec::new(),
        });
        machine.attach_device(0x0000, 0x0002, tty.clone()).unwrap();
        let (stdin, mut write) = pipe().unwrap();
        let sent: Vec<u8> = (0..300).map(|n| n as u8).collect();
        write.write_all(&sent).unwrap();
        let mut stdout = Vec::new();
        run_until_halt(&mut machine, &tty, 0, &stdin, &mut stdout).unwrap();
        assert_eq!(machine.cpu().got, sent);
    }

    struct FirstRead {
        bus: Option<SharedBus>,
        seen: Vec<u8>,
    }

    impl Cpu for FirstRead {
        fn step(&mut self) -> u32 {
            let bus = self.bus.clone().expect("bus installed");
            let mut bus = bus.borrow_mut();
            self.seen.push(bus.read(0x1000));
            self.seen.push(bus.read(0x1001));
            1
        }

        fn halted(&self) -> bool {
            !self.seen.is_empty()
        }

        fn bus_slot(&mut self) -> &mut Option<SharedBus> {
            &mut self.bus
        }
    }

    fn unused_factory() -> Machine<Box<dyn Cpu>> {
        unreachable!("the load-order test does not build the contract machine");
    }

    #[test]
    fn every_load_finishes_before_the_first_instruction() {
        use std::path::PathBuf;

        use mojave_core::Memory;

        use crate::{AddressRange, Contract, Roms};

        let contract = Contract {
            id: "fixture",
            guest_cpu_clock_hz: 0,
            default_load: 0x1000,
            rom: Some(AddressRange {
                start: 0x1000,
                end_exclusive: 0x2000,
            }),
            ram: None,
            cartridge: None,
            factory: unused_factory,
        };
        let dir = std::env::temp_dir();
        let first = dir.join(format!("mojave-before-first-{}", std::process::id()));
        let second = dir.join(format!("mojave-before-second-{}", std::process::id()));
        std::fs::write(&first, [0x11, 0x22]).unwrap();
        std::fs::write(&second, [0xAA]).unwrap();
        let first_arg = format!("{}@1000", first.display());
        let second_arg = format!("{}@1001", second.display());
        let mut machine = Machine::new(FirstRead {
            bus: None,
            seen: Vec::new(),
        });
        machine
            .attach_device(0x1000, 0x1004, Memory::new(4, true))
            .unwrap();
        let tty = Tty::new();
        let (stdin, _write) = pipe().unwrap();
        let mut stdout = Vec::new();
        let roms = Roms::empty();
        let args = [first_arg.as_str(), second_arg.as_str()];
        let loads = super::Loads {
            args: &args,
            roms: &roms,
            contract: &contract,
        };
        let spent = super::run_loaded(&mut machine, &loads, &tty, 0, &stdin, &mut stdout).unwrap();
        assert_eq!(spent, 1);
        assert_eq!(machine.cpu().seen, [0x11, 0xAA]);

        let mut again = Machine::new(FirstRead {
            bus: None,
            seen: Vec::new(),
        });
        again
            .attach_device(0x1000, 0x1004, Memory::new(4, false))
            .unwrap();
        let missing = format!(
            "{}@1001",
            PathBuf::from(&first).with_extension("missing").display()
        );
        let failed_args = [first_arg.as_str(), missing.as_str()];
        let failed_loads = super::Loads {
            args: &failed_args,
            roms: &roms,
            contract: &contract,
        };
        let failed = super::run_loaded(&mut again, &failed_loads, &tty, 0, &stdin, &mut stdout);
        assert!(failed.is_err());
        assert!(again.cpu().seen.is_empty());
        assert_eq!(again.bus().borrow_mut().read(0x1000), 0);
        let _removed = (std::fs::remove_file(first), std::fs::remove_file(second));
    }

    #[test]
    fn a_host_break_sets_tty_status_bit_2() {
        let _guard = crate::host::lock_host_break_for_test();
        let _ = crate::host::take_host_break();
        let (mut machine, tty) = machine(1, 1);
        let (stdin, _write) = pipe().unwrap();
        let mut stdout = Vec::new();
        crate::host::request_host_break();
        run_until_halt(&mut machine, &tty, 0, &stdin, &mut stdout).unwrap();
        assert_eq!(machine.bus().borrow_mut().read(1), 0x06);
    }
}
