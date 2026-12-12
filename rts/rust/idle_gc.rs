use core::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

// IdleGC.c checks the values of RecentActivity.
const YES: usize = 0;
const MAYBE_NO: usize = 1;
const INACTIVE: usize = 2;
const PAUSED: usize = 3;
const DONE_GC: usize = 4;

// Note [Idle GC activity state]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The ticker and scheduler share this state. A transition uses a sequentially
// consistent exchange. An observation uses a relaxed load, as in C.
// Only the ticker accesses the two countdowns. They publish no other data.
// Check both before decrementing them. A zero count triggers on the next tick.
static RECENT_ACTIVITY: AtomicUsize = AtomicUsize::new(YES);
static IDLE_TICKS: AtomicI32 = AtomicI32::new(0);
static INTER_GC_TICKS: AtomicI32 = AtomicI32::new(0);

core::arch::global_asm!(".hidden ghc_rust_idle_gc_swap");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_load");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_pending");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_deadlock");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_tick");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_active");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_done");

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_pending() -> bool {
    ghc_rust_idle_gc_load() == INACTIVE
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_deadlock() -> bool {
    if ghc_rust_idle_gc_load() < DONE_GC {
        ghc_rust_idle_gc_swap(INACTIVE);
        true
    } else {
        false
    }
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_swap(value: usize) -> usize {
    RECENT_ACTIVITY.swap(value, Ordering::SeqCst)
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_load() -> usize {
    RECENT_ACTIVITY.load(Ordering::Relaxed)
}

/// Return true when the ticker must wake the RTS or pause the timer.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_tick(
    enabled: bool,
    delay: i64,
    inter_wait: i64,
    interval: i64,
) -> bool {
    // initTimer starts the ticker only for positive normalized intervals.
    if interval <= 0 {
        return false;
    }
    match ghc_rust_idle_gc_load() {
        YES => {
            ghc_rust_idle_gc_swap(MAYBE_NO);
            IDLE_TICKS.store((delay / interval) as i32, Ordering::Relaxed);
        }
        MAYBE_NO => {
            let idle = IDLE_TICKS.load(Ordering::Relaxed);
            let between = INTER_GC_TICKS.load(Ordering::Relaxed);
            if idle == 0 && between == 0 {
                if enabled {
                    ghc_rust_idle_gc_swap(INACTIVE);
                    INTER_GC_TICKS.store((inter_wait / interval) as i32, Ordering::Relaxed);
                } else {
                    ghc_rust_idle_gc_swap(PAUSED);
                }
                return true;
            }
            if idle != 0 {
                IDLE_TICKS.store(idle.wrapping_sub(1), Ordering::Relaxed);
            }
            if between != 0 {
                INTER_GC_TICKS.store(between.wrapping_sub(1), Ordering::Relaxed);
            }
        }
        _ => {}
    }
    false
}

/// Resume activity unless an idle collection is pending.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_active() -> bool {
    match ghc_rust_idle_gc_load() {
        // A concurrent scheduler may already have resumed the timer.
        PAUSED | DONE_GC => matches!(ghc_rust_idle_gc_swap(YES), PAUSED | DONE_GC),
        INACTIVE => false,
        _ => {
            ghc_rust_idle_gc_swap(YES);
            false
        }
    }
}

/// Return true only after a pending collection has checked for deadlock.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_done(deadlock_detect: bool) -> bool {
    match ghc_rust_idle_gc_load() {
        INACTIVE if deadlock_detect => {
            ghc_rust_idle_gc_swap(DONE_GC);
            return true;
        }
        MAYBE_NO | INACTIVE => {
            ghc_rust_idle_gc_swap(YES);
        }
        _ => {}
    }
    false
}
