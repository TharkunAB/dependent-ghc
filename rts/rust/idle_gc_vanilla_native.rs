#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

include!(env!("IDLE_GC_VANILLA_LAYOUT_RS"));

static RECENT_ACTIVITY: AtomicUsize = AtomicUsize::new(ACTIVITY_YES);
static IDLE_TICKS_TO_GC: AtomicI32 = AtomicI32::new(0);
static INTER_GC_TICKS_TO_GC: AtomicI32 = AtomicI32::new(0);

const ACTIVITY_YES: usize = 0;
const ACTIVITY_MAYBE_NO: usize = 1;
const ACTIVITY_INACTIVE: usize = 2;
const ACTIVITY_PAUSED: usize = 3;
const ACTIVITY_DONE_GC: usize = 4;

unsafe extern "C" {
    static RtsFlags: u8;
    fn wakeUpRts();
    fn pauseTimer();
    fn unpauseTimer();
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe {
        (&raw const RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .read()
    }
}

#[inline]
fn activity() -> usize {
    RECENT_ACTIVITY.load(Ordering::Relaxed)
}

#[inline]
fn set_activity(value: usize) -> usize {
    RECENT_ACTIVITY.swap(value, Ordering::SeqCst)
}

#[inline]
fn ticks(duration: i64, interval: i64) -> i32 {
    match duration.checked_div(interval) {
        Some(value) => value as i32,
        None => unsafe { barf(c"idle GC tick interval is invalid".as_ptr()) },
    }
}

// Note [Vanilla idle GC timer]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// This Linux host has preemption. The vanilla ticker thread uses the same
// idle-GC state transitions as the threaded RTS. It wakes the one capability
// through its poll manager when the idle delay expires.

/// Report whether the scheduler owes an idle GC.
#[unsafe(no_mangle)]
pub extern "C" fn isIdleGcPending() -> bool {
    activity() == ACTIVITY_INACTIVE
}

/// Advance the idle-GC timer after one ticker interval.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn handleIdleGcTick() {
    unsafe {
        let interval = flag::<i64>(FLAGS_TICK_INTERVAL);
        if interval == 0 {
            barf(c"idle GC tick with zero interval".as_ptr());
        }
        match activity() {
            ACTIVITY_YES => {
                set_activity(ACTIVITY_MAYBE_NO);
                IDLE_TICKS_TO_GC.store(ticks(flag(FLAGS_IDLE_DELAY), interval), Ordering::Relaxed);
            }
            ACTIVITY_MAYBE_NO => {
                let idle = IDLE_TICKS_TO_GC.load(Ordering::Relaxed);
                let between = INTER_GC_TICKS_TO_GC.load(Ordering::Relaxed);
                if idle == 0 && between == 0 {
                    if flag::<bool>(FLAGS_DO_IDLE_GC) {
                        set_activity(ACTIVITY_INACTIVE);
                        INTER_GC_TICKS_TO_GC.store(
                            ticks(flag(FLAGS_INTER_IDLE_WAIT), interval),
                            Ordering::Relaxed,
                        );
                        wakeUpRts();
                    } else {
                        set_activity(ACTIVITY_PAUSED);
                        pauseTimer();
                    }
                } else {
                    if idle != 0 {
                        IDLE_TICKS_TO_GC.store(idle - 1, Ordering::Relaxed);
                    }
                    if between != 0 {
                        INTER_GC_TICKS_TO_GC.store(between - 1, Ordering::Relaxed);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Request one deadlock-detection GC unless one already completed.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcDeadlock() -> bool {
    if activity() < ACTIVITY_DONE_GC {
        set_activity(ACTIVITY_INACTIVE);
        true
    } else {
        false
    }
}

/// Record activity and resume the idle-GC timer when needed.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcActive() {
    match activity() {
        ACTIVITY_PAUSED | ACTIVITY_DONE_GC => {
            let previous = set_activity(ACTIVITY_YES);
            if previous == ACTIVITY_PAUSED || previous == ACTIVITY_DONE_GC {
                unsafe { unpauseTimer() };
            }
        }
        ACTIVITY_INACTIVE => {}
        _ => {
            set_activity(ACTIVITY_YES);
        }
    }
}

/// Complete one idle-GC scheduling cycle.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcDone(deadlock_detect: bool) {
    match activity() {
        ACTIVITY_INACTIVE if deadlock_detect => {
            set_activity(ACTIVITY_DONE_GC);
            unsafe { pauseTimer() };
        }
        ACTIVITY_INACTIVE | ACTIVITY_MAYBE_NO => {
            set_activity(ACTIVITY_YES);
        }
        _ => {}
    }
}
