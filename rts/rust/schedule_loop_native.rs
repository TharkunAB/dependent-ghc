#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("SCHEDULE_LOOP_LAYOUT_RS"));

#[repr(C, align(8))]
pub struct NativeMutex([u8; MUTEX_SIZE]);

#[repr(C, align(8))]
struct NativeCondition([u8; COND_SIZE]);

#[unsafe(no_mangle)]
pub static mut sched_mutex: NativeMutex = NativeMutex([0; MUTEX_SIZE]);
static mut SYNC_FINISHED_MUTEX: NativeMutex = NativeMutex([0; MUTEX_SIZE]);
static mut SYNC_FINISHED_COND: NativeCondition = NativeCondition([0; COND_SIZE]);

#[unsafe(no_mangle)]
pub static mut allocated_bytes_at_heapoverflow: u64 = 0;
#[unsafe(no_mangle)]
pub static mut heap_overflow: bool = false;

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
    static n_capabilities: u32;
    static enabled_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut sched_state: usize;
    fn initCapabilities();
    fn initTaskManager();
    fn startWorkerTask(cap: *mut c_void);
    fn pthread_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_cond_init(cond: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_cond_signal(cond: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
    fn ghc_rust_pop_run_queue(
        cap: *mut u8,
        tso: *mut u8,
        layout: *const RunQueueLayout,
    ) -> *mut c_void;
    fn pushOnRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn migrateThread(from: *mut c_void, tso: *mut c_void, to: *mut c_void);
    fn dirty_TSO(cap: *mut c_void, tso: *mut c_void);
    fn dirty_STACK(cap: *mut c_void, stack: *mut c_void);
    fn notifyIdleGcActive();
    fn isIdleGcPending() -> bool;
    fn resumeHeapProfTimer();
    fn pauseHeapProfTimer();
    fn StgRun(entry: *const c_void, reg: *mut u8) -> *mut u8;
    fn interpretBCO(cap: *mut c_void) -> *mut u8;
    fn threadStackOverflow(cap: *mut c_void, tso: *mut c_void);
    fn awakenBlockedExceptionQueue(cap: *mut c_void, tso: *mut c_void);
    fn __errno_location() -> *mut c_int;

    // These are full scheduler areas. Each needs its own native provider.
    fn ghc_rust_schedule_process_inbox(cap_slot: *mut *mut u8);
    fn ghc_rust_schedule_activate_spark(cap: *mut c_void);
    fn ghc_rust_schedule_push_work(cap: *mut c_void, task: *mut c_void);
    fn ghc_rust_schedule_yield(cap_slot: *mut *mut u8, task: *mut c_void);
    fn ghc_rust_schedule_do_gc(
        cap_slot: *mut *mut u8,
        task: *mut c_void,
        force_major: bool,
        overflow: bool,
        deadlock: bool,
        nonconcurrent: bool,
    );
    fn ghc_rust_schedule_delete_thread(tso: *mut c_void);
    fn ghc_rust_schedule_post_run_thread(cap: *mut c_void, tso: *mut c_void);
    fn ghc_rust_schedule_handle_heap_overflow(cap: *mut c_void, tso: *mut c_void) -> bool;
    fn ghc_rust_schedule_need_heap_profile(ready_to_gc: bool) -> bool;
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
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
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
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

#[inline]
fn scheduler_state() -> usize {
    unsafe { AtomicUsize::from_ptr(&raw mut sched_state).load(Ordering::SeqCst) }
}

#[inline]
unsafe fn flags<T: Copy>(offset: usize) -> T {
    unsafe {
        ptr::addr_of!(RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .read()
    }
}

#[inline]
unsafe fn lock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_lock(mutex) } != 0 {
        unsafe { barf(c"native scheduler: mutex lock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn unlock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_unlock(mutex) } != 0 {
        unsafe { barf(c"native scheduler: mutex unlock failed".as_ptr()) };
    }
}

/// Initialize the threaded scheduler and its first worker Tasks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initScheduler() {
    unsafe {
        AtomicUsize::from_ptr(&raw mut sched_state).store(0, Ordering::SeqCst);
        if pthread_mutex_init((&raw mut sched_mutex).cast(), ptr::null()) != 0
            || pthread_mutex_init((&raw mut SYNC_FINISHED_MUTEX).cast(), ptr::null()) != 0
            || pthread_cond_init((&raw mut SYNC_FINISHED_COND).cast(), ptr::null()) != 0
        {
            barf(c"native scheduler: synchronization initialization failed".as_ptr());
        }
        lock((&raw mut sched_mutex).cast());
        allocated_bytes_at_heapoverflow = 0;
        initCapabilities();
        initTaskManager();
        for index in 1..n_capabilities as usize {
            let cap = cap_at(index);
            let cap_lock = cap.add(CAP_LOCK).cast();
            lock(cap_lock);
            startWorkerTask(cap.cast());
            unlock(cap_lock);
        }
        unlock((&raw mut sched_mutex).cast());
    }
}

/// Wake Tasks waiting for a global scheduler synchronization.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_signal_sync_finished() {
    if unsafe { pthread_cond_signal((&raw mut SYNC_FINISHED_COND).cast()) } != 0 {
        unsafe { barf(c"native scheduler: synchronization signal failed".as_ptr()) };
    }
}

#[inline]
unsafe fn find_work(cap: &mut *mut u8) {
    unsafe {
        ghc_rust_schedule_process_inbox(cap);
        if queue_empty(*cap) {
            ghc_rust_schedule_activate_spark((*cap).cast());
        }
    }
}

#[inline]
unsafe fn detect_deadlock(cap: &mut *mut u8, task: *mut u8) {
    unsafe {
        if isIdleGcPending() {
            ghc_rust_schedule_do_gc(cap, task.cast(), true, false, true, false);
        }
    }
}

#[inline]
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

unsafe fn handle_finished(cap: *mut u8, task: *mut u8, tso: *mut u8) -> bool {
    unsafe {
        awakenBlockedExceptionQueue(cap.cast(), tso.cast());
        let bound = read::<*mut u8>(tso, TSO_BOUND);
        if bound.is_null() {
            return false;
        }
        let incall = read::<*mut u8>(task, TASK_INCALL);
        if bound != incall {
            barf(c"finished bound thread that is not mine".as_ptr());
        }
        let result = read::<*mut *mut u8>(incall, INCALL_RET);
        if read::<u16>(tso, TSO_WHAT_NEXT) as usize == THREAD_COMPLETE {
            if !result.is_null() {
                let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
                let sp = read::<*mut u8>(stack, STACK_SP);
                result.write(read(sp, STOP_RESULT));
            }
            write(incall, INCALL_RSTAT, STATUS_SUCCESS as u32);
        } else {
            if !result.is_null() {
                result.write(ptr::null_mut());
            }
            let status = if scheduler_state() >= SCHED_INTERRUPTING_VALUE {
                if heap_overflow {
                    STATUS_HEAP_EXHAUSTED
                } else {
                    STATUS_INTERRUPTED
                }
            } else {
                STATUS_KILLED
            };
            write(incall, INCALL_RSTAT, status as u32);
        }
        write(tso, TSO_BOUND, ptr::null_mut::<u8>());
        write(incall, INCALL_TSO, ptr::null_mut::<u8>());
        true
    }
}

// Note [Native scheduler loop]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A Task owns one capability while it selects and runs a TSO. The STG call
// can return a different register table after a GC. Read the current TSO
// from that table before handling the thread's return reason.

/// Run the threaded scheduler until a bound call or worker exits.
///
/// # Safety
///
/// `task` must own `initial`. Every scheduler area called here must preserve
/// that ownership or return the capability newly owned by the Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule(initial: *mut u8, task: *mut u8) -> *mut u8 {
    unsafe {
        let mut cap = initial;
        loop {
            if read::<bool>(cap, CAP_IN_HASKELL) {
                errorBelch(
                    c"schedule: re-entered unsafely. Perhaps a foreign import unsafe should be safe."
                        .as_ptr(),
                );
                stg_exit(1);
            }
            let state = scheduler_state();
            if state == SCHED_INTERRUPTING_VALUE {
                ghc_rust_schedule_do_gc(&raw mut cap, task.cast(), true, false, false, false);
                if scheduler_state() != SCHED_SHUTTING_DOWN_VALUE {
                    barf(c"native scheduler: interruption GC did not stop the RTS".as_ptr());
                }
            } else if state != 0 && state != SCHED_SHUTTING_DOWN_VALUE {
                barf(c"native scheduler: invalid state".as_ptr());
            }
            if scheduler_state() == SCHED_SHUTTING_DOWN_VALUE {
                let incall = read::<*mut u8>(task, TASK_INCALL);
                if read::<*mut u8>(incall, INCALL_TSO).is_null() && queue_empty(cap) {
                    return cap;
                }
            }

            find_work(&mut cap);
            ghc_rust_schedule_push_work(cap.cast(), task.cast());
            if queue_empty(cap) {
                detect_deadlock(&mut cap, task);
            }
            ghc_rust_schedule_yield(&raw mut cap, task.cast());
            if queue_empty(cap) {
                continue;
            }

            let head = read::<*mut u8>(cap, CAP_RUN_HD);
            let mut tso = ghc_rust_pop_run_queue(cap, head, &run_queue_layout()).cast::<u8>();
            let bound = read::<*mut u8>(tso, TSO_BOUND);
            let incall = read::<*mut u8>(task, TASK_INCALL);
            if !bound.is_null() && read::<*mut u8>(bound, INCALL_TASK) != task {
                pushOnRunQueue(cap.cast(), tso.cast());
                continue;
            }
            if bound.is_null() && !read::<*mut u8>(incall, INCALL_TSO).is_null() {
                pushOnRunQueue(cap.cast(), tso.cast());
                continue;
            }

            let state = scheduler_state();
            let what = read::<u16>(tso, TSO_WHAT_NEXT) as usize;
            if state >= SCHED_INTERRUPTING_VALUE && what != THREAD_COMPLETE && what != THREAD_KILLED
            {
                ghc_rust_schedule_delete_thread(tso.cast());
            }
            if read::<bool>(cap, CAP_DISABLED) && bound.is_null() {
                let enabled = enabled_capabilities as usize;
                let index = match (read::<u32>(cap, CAP_NO) as usize).checked_rem(enabled) {
                    Some(index) => index,
                    None => barf(c"native scheduler: no enabled capability".as_ptr()),
                };
                let destination = cap_at(index);
                migrateThread(cap.cast(), tso.cast(), destination.cast());
                continue;
            }
            if flags::<i32>(FLAGS_CTXT_SWITCH_TICKS) == 0 && !queue_empty(cap) {
                AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast()).store(1, Ordering::Relaxed);
            }

            loop {
                let previous = read::<u16>(tso, TSO_WHAT_NEXT);
                let reg = cap.add(CAP_REG_OFFSET);
                write(reg, REG_CURRENT_TSO, tso);
                resumeHeapProfTimer();
                (*__errno_location()) = read::<u32>(tso, TSO_SAVED_ERRNO) as c_int;
                AtomicI32::from_ptr(cap.add(CAP_INTERRUPT).cast()).store(0, Ordering::Relaxed);
                write(cap, CAP_IN_HASKELL, true);
                AtomicU32::from_ptr(cap.add(CAP_IDLE).cast()).store(0, Ordering::Relaxed);
                dirty_TSO(cap.cast(), tso.cast());
                dirty_STACK(cap.cast(), read::<*mut u8>(tso, TSO_STACKOBJ).cast());
                notifyIdleGcActive();

                let reason = match previous as usize {
                    THREAD_KILLED | THREAD_COMPLETE => RET_THREAD_FINISHED,
                    THREAD_RUN_GHC => {
                        let updated = StgRun(
                            ptr::addr_of!(stg_returnToStackTop).cast(),
                            cap.add(CAP_REG_OFFSET),
                        );
                        cap = updated.wrapping_sub(CAP_REG_OFFSET);
                        read::<usize>(updated, REG_RET)
                    }
                    THREAD_INTERPRET => {
                        cap = interpretBCO(cap.cast());
                        read::<usize>(cap.add(CAP_REG_OFFSET), REG_RET)
                    }
                    _ => barf(c"native scheduler: invalid what_next".as_ptr()),
                };

                write(cap, CAP_IN_HASKELL, false);
                let reg = cap.add(CAP_REG_OFFSET);
                let current = read::<*mut u8>(reg, REG_CURRENT_TSO);
                tso = current;
                write(reg, REG_CURRENT_TSO, ptr::null_mut::<u8>());
                write(current, TSO_SAVED_ERRNO, *__errno_location() as u32);
                pauseHeapProfTimer();
                ghc_rust_schedule_post_run_thread(cap.cast(), current.cast());

                let mut ready_to_gc = false;
                match reason {
                    RET_HEAP_OVERFLOW => {
                        ready_to_gc =
                            ghc_rust_schedule_handle_heap_overflow(cap.cast(), current.cast());
                    }
                    RET_STACK_OVERFLOW => {
                        threadStackOverflow(cap.cast(), current.cast());
                        pushOnRunQueue(cap.cast(), current.cast());
                    }
                    RET_THREAD_YIELDING => {
                        if handle_yield(cap, current, previous) {
                            continue;
                        }
                    }
                    RET_THREAD_BLOCKED => {}
                    RET_THREAD_FINISHED => {
                        if handle_finished(cap, task, current) {
                            return cap;
                        }
                    }
                    _ => barf(c"native scheduler: invalid thread return code".as_ptr()),
                }
                if ready_to_gc || ghc_rust_schedule_need_heap_profile(ready_to_gc) {
                    ghc_rust_schedule_do_gc(
                        &raw mut cap,
                        task.cast(),
                        false,
                        ready_to_gc,
                        false,
                        false,
                    );
                }
                break;
            }
        }
    }
}
