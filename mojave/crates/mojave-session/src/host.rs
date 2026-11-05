//! Host signals. SIGINT is TTY break. SIGQUIT ends the emulator.

#[cfg(test)]
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
#[cfg(test)]
use std::sync::{Mutex, MutexGuard};

const SIGINT: i32 = 2;
const SIGQUIT: i32 = 3;
const SIGTTOU: i32 = 22;
const SIG_IGN: usize = 1;

static BREAK: AtomicBool = AtomicBool::new(false);
static QUIT: AtomicBool = AtomicBool::new(false);
static OLD_PGRP: AtomicI32 = AtomicI32::new(-1);

unsafe extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
    fn setpgid(pid: i32, pgid: i32) -> i32;
    fn getpid() -> i32;
    fn getpgrp() -> i32;
    fn tcsetpgrp(fd: i32, pgid: i32) -> i32;
    fn isatty(fd: i32) -> i32;
}

extern "C" fn on_int(_: i32) {
    BREAK.store(true, Ordering::SeqCst);
}

extern "C" fn on_quit(_: i32) {
    QUIT.store(true, Ordering::SeqCst);
}

/// Install SIGINT as break and SIGQUIT as host quit. Safe to call more than once.
pub fn install_host_signals() {
    // SAFETY: the handlers only store atomics.
    unsafe {
        signal(SIGINT, on_int as *const () as usize);
        signal(SIGQUIT, on_quit as *const () as usize);
    }
}

/// True once when SIGINT (Ctrl+C) arrived since the last take.
pub fn take_host_break() -> bool {
    #[cfg(test)]
    {
        // A test holding [`lock_host_break_for_test`] owns the flag on this thread.
        if HOLDING_BREAK_LOCK.with(Cell::get) {
            return BREAK.swap(false, Ordering::SeqCst);
        }
        // Another thread owns it: do not steal the pending break.
        let Ok(_guard) = BREAK_TEST_LOCK.try_lock() else {
            return false;
        };
        BREAK.swap(false, Ordering::SeqCst)
    }
    #[cfg(not(test))]
    {
        BREAK.swap(false, Ordering::SeqCst)
    }
}

/// True once when SIGQUIT (Ctrl+\) arrived since the last take.
pub fn take_host_quit() -> bool {
    QUIT.swap(false, Ordering::SeqCst)
}

/// Make this process the foreground group so Ctrl+C does not interrupt `make`.
pub fn claim_terminal(fd: i32) {
    // SAFETY: `fd` is the caller's stdin. SIGTTOU is ignored so `tcsetpgrp`
    // from the background does not stop the process.
    unsafe {
        if isatty(fd) == 0 {
            return;
        }
        let _ignored = signal(SIGTTOU, SIG_IGN);
        OLD_PGRP.store(getpgrp(), Ordering::SeqCst);
        let _ignored = setpgid(0, 0);
        let _ignored = tcsetpgrp(fd, getpid());
    }
}

/// Give the terminal back to the process group that called [`claim_terminal`].
pub fn release_terminal(fd: i32) {
    let old = OLD_PGRP.swap(-1, Ordering::SeqCst);
    if old < 0 {
        return;
    }
    // SAFETY: `old` is the pgrp captured by `claim_terminal`.
    unsafe {
        let _ignored = tcsetpgrp(fd, old);
    }
}

#[cfg(test)]
static BREAK_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
thread_local! {
    static HOLDING_BREAK_LOCK: Cell<bool> = const { Cell::new(false) };
}

/// Guard that serializes tests which inject a host break.
#[cfg(test)]
pub(crate) struct HostBreakGuard {
    _lock: MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for HostBreakGuard {
    fn drop(&mut self) {
        HOLDING_BREAK_LOCK.with(|cell| cell.set(false));
    }
}

/// Serialize tests that poke the global break flag.
#[cfg(test)]
pub(crate) fn lock_host_break_for_test() -> HostBreakGuard {
    let lock = BREAK_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    HOLDING_BREAK_LOCK.with(|cell| cell.set(true));
    HostBreakGuard { _lock: lock }
}

#[cfg(test)]
pub(crate) fn request_host_break() {
    BREAK.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::{lock_host_break_for_test, request_host_break, take_host_break, take_host_quit};

    #[test]
    fn take_swaps_the_pending_flags() {
        let _guard = lock_host_break_for_test();
        let _ = take_host_break();
        let _ = take_host_quit();
        assert!(!take_host_break());
        assert!(!take_host_quit());
        request_host_break();
        assert!(take_host_break());
        assert!(!take_host_break());
        super::QUIT.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(take_host_quit());
        assert!(!take_host_quit());
    }
}
