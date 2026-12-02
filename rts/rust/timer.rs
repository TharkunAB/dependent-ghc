use core::ffi::c_int;
use core::sync::atomic::{AtomicI32, Ordering};

static CONTEXT_TICKS: AtomicI32 = AtomicI32::new(0);
static EVENTLOG_TICKS: AtomicI32 = AtomicI32::new(0);

// Note [Ticker countdown ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The ticker calls each countdown from one callback thread. C keeps the
// interval and the actions. Rust keeps the countdowns in atomic storage.
fn tick(countdown: &AtomicI32, interval: c_int) -> bool {
    let remaining = countdown.fetch_sub(1, Ordering::Relaxed).wrapping_sub(1);
    if remaining <= 0 {
        countdown.store(interval, Ordering::Relaxed);
        true
    } else {
        false
    }
}

core::arch::global_asm!(".hidden ghc_rust_context_switch_tick");
core::arch::global_asm!(".hidden ghc_rust_eventlog_flush_tick");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_context_switch_tick(interval: c_int) -> bool {
    tick(&CONTEXT_TICKS, interval)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_eventlog_flush_tick(interval: c_int) -> bool {
    tick(&EVENTLOG_TICKS, interval)
}
