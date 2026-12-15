#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

#[repr(C)]
struct RunQueueLayout {
    head_offset: usize,
    tail_offset: usize,
    count_offset: usize,
    prev_offset: usize,
    link_offset: usize,
    end: *mut c_void,
}

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_returnToStackTop: u8;
    static RtsFlags: u8;
    static sched_state: AtomicUsize;
    static heap_overflow: bool;
    fn __errno_location() -> *mut c_int;
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
    fn barf(format: *const c_char, ...) -> !;
    fn pollCompletedTimeoutsOrIO(manager: *mut u8);
    fn awaitCompletedTimeoutsOrIO(manager: *mut u8) -> bool;
    fn isIdleGcPending() -> bool;
    fn notifyIdleGcActive();
    fn resumeHeapProfTimer();
    fn pauseHeapProfTimer();
    fn StgRun(entry: *const c_void, reg: *mut u8) -> *mut u8;
    fn interpretBCO(cap: *mut c_void) -> *mut u8;
    fn threadStackOverflow(cap: *mut c_void, tso: *mut c_void);
    fn awakenBlockedExceptionQueue(cap: *mut c_void, tso: *mut c_void);
    fn dirty_TSO(cap: *mut c_void, tso: *mut c_void);
    fn dirty_STACK(cap: *mut c_void, stack: *mut c_void);
    fn pushOnRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn deleteThread(tso: *mut c_void);
    fn ghc_rust_pop_run_queue(
        cap: *mut u8,
        tso: *mut u8,
        layout: *const RunQueueLayout,
    ) -> *mut c_void;
    fn ghc_rust_schedule_do_gc(
        cap_slot: *mut *mut u8,
        task: *mut c_void,
        force_major: bool,
        overflow: bool,
        deadlock: bool,
        nonconcurrent: bool,
    );
    fn ghc_rust_schedule_post_run_thread(cap: *mut u8, tso: *mut u8);
    fn ghc_rust_schedule_handle_heap_overflow(cap: *mut u8, tso: *mut u8) -> bool;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn end_queue() -> *mut u8 {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
fn run_queue_layout() -> RunQueueLayout {
    RunQueueLayout {
        head_offset: CAP_RUN_HD,
        tail_offset: CAP_RUN_TL,
        count_offset: CAP_N_RUN,
        prev_offset: TSO_PREV,
        link_offset: TSO_LINK,
        end: end_queue().cast(),
    }
}

#[inline]
unsafe fn queue_empty(cap: *mut u8) -> bool {
    unsafe { read::<*mut u8>(cap, CAP_RUN_HD) == end_queue() }
}

#[inline]
fn scheduler_state() -> usize {
    unsafe { sched_state.load(Ordering::SeqCst) }
}

unsafe fn handle_finished(cap: *mut u8, task: *mut u8, tso: *mut u8) -> bool {
    unsafe {
        awakenBlockedExceptionQueue(cap.cast(), tso.cast());
        let bound = read::<*mut u8>(tso, TSO_BOUND);
        if bound.is_null() {
            return false;
        }
        let incall = read::<*mut u8>(task, TASK_INCALL);
        if bound != incall {
            appendToRunQueue(cap.cast(), tso.cast());
            return false;
        }
        let result = read::<*mut *mut u8>(incall, INCALL_RET);
        if read::<u16>(tso, TSO_WHAT_NEXT) as usize == THREAD_COMPLETE_VALUE {
            if !result.is_null() {
                let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
                let sp = read::<*mut u8>(stack, STACK_SP);
                result.write(read(sp, STOP_RESULT));
            }
            write(incall, INCALL_RSTAT, STATUS_SUCCESS_VALUE as u32);
        } else {
            if !result.is_null() {
                result.write(ptr::null_mut());
            }
            let status = if scheduler_state() >= SCHED_INTERRUPTING_VALUE {
                if heap_overflow {
                    STATUS_HEAP_EXHAUSTED_VALUE
                } else {
                    STATUS_INTERRUPTED_VALUE
                }
            } else {
                STATUS_KILLED_VALUE
            };
            write(incall, INCALL_RSTAT, status as u32);
        }
        write(tso, TSO_BOUND, ptr::null_mut::<u8>());
        write(incall, INCALL_TSO, ptr::null_mut::<u8>());
        true
    }
}

unsafe fn handle_yield(cap: *mut u8, tso: *mut u8, previous: u16) -> bool {
    unsafe {
        if read::<u16>(tso, TSO_WHAT_NEXT) != previous {
            return true;
        }
        let context = AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast());
        if context.load(Ordering::Relaxed) != 0 {
            context.store(0, Ordering::Relaxed);
            appendToRunQueue(cap.cast(), tso.cast());
        } else {
            pushOnRunQueue(cap.cast(), tso.cast());
        }
        false
    }
}

// Note [Vanilla scheduler order]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Poll for completed I/O without blocking. Run deadlock detection if the run
// queue is still empty. Only then wait for I/O, timeouts, or signals. This
// order lets deadlock detection run before the blocking wait.

/// Run the single-capability scheduler until a bound TSO finishes.
///
/// # Safety
///
/// `task` must own `initial`. A safe foreign call must leave the Task's
/// InCall on the suspended list before the scheduler runs another TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule(initial: *mut u8, task: *mut u8) -> *mut u8 {
    unsafe {
        let mut cap = initial;
        loop {
            if read::<bool>(cap, CAP_IN_HASKELL) {
                errorBelch(c"schedule: re-entered unsafely. Perhaps a foreign import unsafe should be safe.".as_ptr());
                stg_exit(1);
            }
            let state = scheduler_state();
            if state == SCHED_INTERRUPTING_VALUE {
                ghc_rust_schedule_do_gc(&raw mut cap, task.cast(), true, false, false, false);
            } else if state != 0 && state != SCHED_SHUTTING_DOWN_VALUE {
                barf(c"native vanilla scheduler: invalid state".as_ptr());
            }
            if scheduler_state() == SCHED_SHUTTING_DOWN_VALUE {
                let incall = read::<*mut u8>(task, TASK_INCALL);
                if read::<*mut u8>(incall, INCALL_TSO).is_null() && queue_empty(cap) {
                    return cap;
                }
            }

            pollCompletedTimeoutsOrIO(read(cap, CAP_IOMGR));
            if queue_empty(cap) && isIdleGcPending() {
                ghc_rust_schedule_do_gc(&raw mut cap, task.cast(), true, false, true, false);
            }
            if queue_empty(cap) {
                awaitCompletedTimeoutsOrIO(read(cap, CAP_IOMGR));
                if queue_empty(cap) {
                    continue;
                }
            }

            let head = read::<*mut u8>(cap, CAP_RUN_HD);
            let mut tso = ghc_rust_pop_run_queue(cap, head, &run_queue_layout()).cast::<u8>();
            let state = scheduler_state();
            let what = read::<u16>(tso, TSO_WHAT_NEXT) as usize;
            if state >= SCHED_INTERRUPTING_VALUE
                && what != THREAD_COMPLETE_VALUE
                && what != THREAD_KILLED_VALUE
            {
                deleteThread(tso.cast());
            }
            if read::<i32>(&raw const RtsFlags, FLAGS_CTXT_SWITCH_TICKS) == 0 && !queue_empty(cap) {
                AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast()).store(1, Ordering::Relaxed);
            }

            'run_thread: loop {
                let previous = read::<u16>(tso, TSO_WHAT_NEXT);
                let reg = cap.add(CAP_REG_OFFSET);
                write(reg, REG_CURRENT_TSO, tso);
                resumeHeapProfTimer();
                *__errno_location() = read::<u32>(tso, TSO_SAVED_ERRNO) as c_int;
                AtomicI32::from_ptr(cap.add(CAP_INTERRUPT).cast()).store(0, Ordering::Relaxed);
                write(cap, CAP_IN_HASKELL, true);
                AtomicU32::from_ptr(cap.add(CAP_IDLE).cast()).store(0, Ordering::Relaxed);
                dirty_TSO(cap.cast(), tso.cast());
                dirty_STACK(cap.cast(), read::<*mut u8>(tso, TSO_STACKOBJ).cast());
                notifyIdleGcActive();

                let reason = match previous as usize {
                    THREAD_KILLED_VALUE | THREAD_COMPLETE_VALUE => RET_THREAD_FINISHED_VALUE,
                    THREAD_RUN_GHC_VALUE => {
                        let updated = StgRun(
                            (&raw const stg_returnToStackTop).cast(),
                            cap.add(CAP_REG_OFFSET),
                        );
                        cap = updated.sub(CAP_REG_OFFSET);
                        read::<usize>(updated, REG_RET)
                    }
                    THREAD_INTERPRET_VALUE => {
                        cap = interpretBCO(cap.cast());
                        read::<usize>(cap.add(CAP_REG_OFFSET), REG_RET)
                    }
                    _ => barf(c"native vanilla scheduler: invalid what_next".as_ptr()),
                };

                write(cap, CAP_IN_HASKELL, false);
                let reg = cap.add(CAP_REG_OFFSET);
                tso = read::<*mut u8>(reg, REG_CURRENT_TSO);
                write(reg, REG_CURRENT_TSO, ptr::null_mut::<u8>());
                write(tso, TSO_SAVED_ERRNO, *__errno_location() as u32);
                pauseHeapProfTimer();
                ghc_rust_schedule_post_run_thread(cap, tso);

                let mut ready_to_gc = false;
                match reason {
                    RET_HEAP_OVERFLOW_VALUE => {
                        ready_to_gc = ghc_rust_schedule_handle_heap_overflow(cap, tso);
                    }
                    RET_STACK_OVERFLOW_VALUE => {
                        threadStackOverflow(cap.cast(), tso.cast());
                        pushOnRunQueue(cap.cast(), tso.cast());
                    }
                    RET_THREAD_YIELDING_VALUE => {
                        if handle_yield(cap, tso, previous) {
                            continue 'run_thread;
                        }
                    }
                    RET_THREAD_BLOCKED_VALUE => {}
                    RET_THREAD_FINISHED_VALUE => {
                        if handle_finished(cap, task, tso) {
                            return cap;
                        }
                    }
                    _ => barf(c"native vanilla scheduler: invalid return code".as_ptr()),
                }
                if ready_to_gc {
                    ghc_rust_schedule_do_gc(&raw mut cap, task.cast(), false, true, false, false);
                }
                break;
            }
        }
    }
}
