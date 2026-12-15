use core::ffi::c_int;
use core::sync::atomic::{AtomicI32, Ordering};

static CONTEXT_TICKS: AtomicI32 = AtomicI32::new(0);
static EVENTLOG_TICKS: AtomicI32 = AtomicI32::new(0);
static HEAP_PROFILE_TICKS: AtomicI32 = AtomicI32::new(0);
static TICKY_SAMPLE_TICKS: AtomicI32 = AtomicI32::new(0);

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
core::arch::global_asm!(".hidden ghc_rust_prof_timer_init");
core::arch::global_asm!(".hidden ghc_rust_heap_prof_tick");
core::arch::global_asm!(".hidden ghc_rust_ticky_sample_tick");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_context_switch_tick(interval: c_int) -> bool {
    interval > 0 && tick(&CONTEXT_TICKS, interval)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_eventlog_flush_tick(interval: c_int, running: bool) -> bool {
    running && interval > 0 && tick(&EVENTLOG_TICKS, interval)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_prof_timer_init(interval: c_int) {
    HEAP_PROFILE_TICKS.store(interval, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_heap_prof_tick(interval: c_int) -> bool {
    tick(&HEAP_PROFILE_TICKS, interval)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_ticky_sample_tick(interval: c_int) -> bool {
    tick(&TICKY_SAMPLE_TICKS, interval)
}

// The nonprofiling RTS rejects heap-profile options. Its profile timers do
// not start, and a requested census has no effect.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
static mut performHeapProfile: bool = false;

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
static mut total_ticks: u32 = 0;

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn startProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn stopProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn startHeapProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn stopHeapProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn pauseHeapProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn resumeHeapProfTimer() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn requestHeapCensus() {}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn initProfTimer() {
    unsafe { performHeapProfile = false };
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
extern "C" fn handleProfTick() {}
