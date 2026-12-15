#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("SCHEDULE_SHUTDOWN_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static MainCapability: u8;
    static mut sched_state: usize;
    static mut sched_mutex: u8;
    fn newBoundTask() -> *mut u8;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn ghc_rust_schedule_do_gc(
        cap: *mut *mut u8,
        task: *mut c_void,
        force_major: bool,
        is_overflow_gc: bool,
        deadlock_detect: bool,
        nonconcurrent: bool,
    );
    fn releaseCapability(cap: *mut u8);
    fn releaseCapability_(cap: *mut u8, always_wakeup: bool);
    fn exitMyTask();
    fn freeTaskManager() -> u32;
    fn throwToSingleThreaded(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
    fn freeCapabilityIOManager(manager: *mut u8);
    fn freeSparkPool(pool: *mut c_void);
    fn stgFree(pointer: *mut c_void);
    fn stgFreeAligned(pointer: *mut c_void);
    fn stopIOManager();
    fn yieldThread();
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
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
fn scheduler_state() -> usize {
    unsafe { AtomicUsize::from_ptr(&raw mut sched_state).load(Ordering::SeqCst) }
}

#[inline]
fn set_scheduler_state(state: usize) {
    unsafe { AtomicUsize::from_ptr(&raw mut sched_state).store(state, Ordering::SeqCst) }
}

#[inline]
unsafe fn lock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_lock(mutex) } != 0 {
        unsafe { barf(c"native scheduler shutdown: mutex lock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn unlock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_unlock(mutex) } != 0 {
        unsafe { barf(c"native scheduler shutdown: mutex unlock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { capabilities.add(index).read() }
}

/// Delete a thread unless it is still executing a foreign call.
///
/// # Safety
///
/// The caller must own the TSO or all capabilities.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn deleteThread(tso: *mut u8) {
    unsafe {
        let blocked = read::<u32>(tso, TSO_WHY_BLOCKED) as usize;
        if blocked != BLOCKED_ON_CCALL_VALUE && blocked != BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE {
            let cap = read::<*mut u8>(tso, TSO_CAP);
            throwToSingleThreaded(cap.cast(), tso.cast(), ptr::null_mut());
        }
    }
}

/// Kill every TSO in the generation lists during the final major GC.
///
/// # Safety
///
/// The caller must own every capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn deleteAllThreads() {
    unsafe {
        let count = read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS) as usize;
        let end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        for index in 0..count {
            let generation = generations.add(index * GENERATION_BYTES);
            let mut tso = read::<*mut u8>(generation, GEN_THREADS);
            while tso != end {
                let next = read::<*mut u8>(tso, TSO_GLOBAL_LINK);
                deleteThread(tso);
                tso = next;
            }
        }
    }
}

// Note [Native scheduler shutdown ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The final major GC changes the scheduler state to SHUTTING_DOWN. Each
// capability then drains its run queue and worker list before teardown.
// Keep the Task as the capability owner after the drain. A foreign call can
// return later unless the caller requests a safe shutdown.
unsafe fn shutdown_capability(cap: *mut u8, task: *mut u8, wait_foreign: bool) {
    unsafe {
        write(task, TASK_CAP, cap);
        loop {
            if scheduler_state() != SCHED_SHUTTING_DOWN_VALUE {
                barf(c"shutdownCapability: scheduler has not shut down".as_ptr());
            }
            let mutex = cap.add(CAP_LOCK).cast();
            lock(mutex);
            if !read::<*mut u8>(cap, CAP_RUNNING_TASK).is_null() {
                unlock(mutex);
                yieldThread();
                continue;
            }
            write(cap, CAP_RUNNING_TASK, task);

            // Linux cannot reliably identify a dead pthread. Keep spare
            // workers in the list until their normal exit removes them.
            if read::<u32>(cap, CAP_RUN_COUNT) != 0
                || !read::<*mut u8>(cap, CAP_SPARE_WORKERS).is_null()
            {
                releaseCapability_(cap, false);
                unlock(mutex);
                yieldThread();
                continue;
            }
            if wait_foreign && !read::<*mut u8>(cap, CAP_SUSPENDED_CCALLS).is_null() {
                write(cap, CAP_RUNNING_TASK, ptr::null_mut::<u8>());
                unlock(mutex);
                stopIOManager();
                yieldThread();
                continue;
            }
            unlock(mutex);
            return;
        }
    }
}

/// Drain every capability after the final major GC.
///
/// # Safety
///
/// `task` must own the shutdown in-call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shutdownCapabilities(task: *mut u8, wait_foreign: bool) {
    unsafe {
        let incall = read::<*mut u8>(task, TASK_INCALL);
        if incall.is_null() || !read::<*mut u8>(incall, INCALL_TSO).is_null() {
            barf(c"shutdownCapabilities: Task still owns a TSO".as_ptr());
        }
        for index in 0..n_capabilities as usize {
            shutdown_capability(cap_at(index), task, wait_foreign);
        }
    }
}

/// Request the final major GC, then drain each capability and leave the Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitScheduler(wait_foreign: bool) {
    unsafe {
        let task = newBoundTask();
        if scheduler_state() < SCHED_SHUTTING_DOWN_VALUE {
            set_scheduler_state(SCHED_INTERRUPTING_VALUE);
            let mut cap = read::<*mut u8>(task, TASK_CAP);
            waitForCapability(&raw mut cap, task);
            ghc_rust_schedule_do_gc(&raw mut cap, task.cast(), true, false, false, true);
            let incall = read::<*mut u8>(task, TASK_INCALL);
            if !read::<*mut u8>(incall, INCALL_TSO).is_null() {
                barf(c"exitScheduler: Task still owns a TSO".as_ptr());
            }
            releaseCapability(cap);
        }
        if scheduler_state() != SCHED_SHUTTING_DOWN_VALUE {
            barf(c"exitScheduler: final GC did not shut down scheduler".as_ptr());
        }
        shutdownCapabilities(task, wait_foreign);
        exitMyTask();
    }
}

unsafe fn free_capability(cap: *mut u8) {
    unsafe {
        let manager = read::<*mut u8>(cap, CAP_IOMGR);
        freeCapabilityIOManager(manager);
        stgFree(manager.cast());
        stgFree(read::<*mut c_void>(cap, CAP_MUT_LISTS));
        stgFree(read::<*mut c_void>(cap, CAP_SAVED_MUT_LISTS));
        let segments = read::<*mut c_void>(cap, CAP_CURRENT_SEGMENTS);
        if !segments.is_null() {
            stgFree(segments);
        }
        freeSparkPool(read::<*mut c_void>(cap, CAP_SPARKS));
        // Tracing is disabled by initTracing in this native RTS path.
    }
}

/// Free capability-owned allocations after all Tasks stop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeCapabilities() {
    unsafe {
        let main = (&raw const MainCapability).cast_mut();
        for index in 0..n_capabilities as usize {
            let cap = cap_at(index);
            free_capability(cap);
            if cap != main {
                stgFreeAligned(cap.cast());
            }
        }
    }
}

/// Release stopped Tasks and capability storage under the scheduler lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeScheduler() {
    unsafe {
        let mutex = (&raw mut sched_mutex).cast();
        lock(mutex);
        if freeTaskManager() == 0 {
            freeCapabilities();
        }
        unlock(mutex);
        if pthread_mutex_destroy(mutex) != 0 {
            barf(c"freeScheduler: mutex close failed".as_ptr());
        }
    }
}
