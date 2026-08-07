//! Temporary reactor tracing, added to investigate a deadlock seen only on
//! 32-bit PowerPC musl (`powerpc-unknown-linux-musl`, Turris 1.x routers).
//!
//! On that target every reactor-driven operation stalls: epoll reports the
//! event with the correct token, and nothing polls the task again. Blocking
//! I/O, raw mio and tokio timers all work, so the fault sits somewhere on the
//! path from the epoll event to the task being scheduled again.
//!
//! This module traces every hop on that path so the break can be located
//! without a debugger on the device. It is off unless `TOKIO_PPCDBG` is set in
//! the environment, so an instrumented build behaves normally otherwise.
//!
//! Not intended for upstream: it prints from inside the driver and from the
//! waker path, which is neither cheap nor async-signal-safe.

use std::sync::atomic::{AtomicU8, Ordering};

const UNKNOWN: u8 = 0;
const OFF: u8 = 1;
const ON: u8 = 2;

static STATE: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Whether tracing is switched on, decided once from `TOKIO_PPCDBG`.
///
/// Deliberately not a `OnceLock`: this is called from inside the I/O driver,
/// and a racing double read of the environment is harmless here.
#[inline]
pub(crate) fn enabled() -> bool {
    match STATE.load(Ordering::Relaxed) {
        ON => true,
        OFF => false,
        _ => {
            let on = std::env::var_os("TOKIO_PPCDBG").is_some_and(|v| v != "0");
            STATE.store(if on { ON } else { OFF }, Ordering::Relaxed);
            on
        }
    }
}

/// Identifies the thread in the trace, since the whole question is which
/// thread observes the event and which one fails to act on it.
pub(crate) fn tid() -> u64 {
    // `std::thread::ThreadId::as_u64` is still unstable, so the address of a
    // thread-local stands in as a stable per-thread identifier.
    thread_local! {
        static ANCHOR: u8 = const { 0 };
    }
    ANCHOR.with(|a| std::ptr::from_ref(a) as usize as u64)
}

macro_rules! ppcdbg {
    ($($arg:tt)*) => {
        if crate::ppcdbg::enabled() {
            // Built as one string and written with a single `eprintln!` so
            // lines from different threads do not interleave mid-message.
            let line = format!($($arg)*);
            eprintln!("[ppcdbg t{:x}] {}", crate::ppcdbg::tid(), line);
        }
    };
}
