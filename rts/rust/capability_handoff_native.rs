#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("CAPABILITY_HANDOFF_LAYOUT_RS"));

static LAST_FREE_CAPABILITY: AtomicPtr<u8> = AtomicPtr::new(ptr::null_mut());

#[unsafe(no_mangle)]
pub static mut rts_pausing_task: *mut c_void = ptr::null_mut();

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static mut capabilities: *mut *mut u8;
    static enabled_capabilities: u32;
    static n_numa_nodes: u32;
    static mut pending_sync: *mut u8;
    static sched_state: usize;
    fn isIdleGcPending() -> bool;
    fn startWorkerTask(cap: *mut c_void);
    fn newBoundTask() -> *mut u8;
    fn exitMyTask();
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
    fn barf(format: *const c_char, ...) -> !;
    fn sched_yield() -> c_int;
    fn gcWorkerThread(cap: *mut u8);
    fn workerTaskStop(task: *mut u8);
    fn shutdownThread() -> !;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_cond_signal(cond: *mut c_void) -> c_int;
    fn pthread_cond_wait(cond: *mut c_void, mutex: *mut c_void) -> c_int;
}

#[inline]
unsafe fn read<T: Copy>(base: *mut u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
unsafe fn load_ptr(base: *mut u8, offset: usize, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).load(order) }
}

#[inline]
unsafe fn store_ptr(base: *mut u8, offset: usize, value: *mut u8, order: Ordering) {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).store(value, order) }
}

#[inline]
unsafe fn lock(base: *mut u8, offset: usize) {
    if unsafe { pthread_mutex_lock(base.add(offset).cast()) } != 0 {
        unsafe { barf(c"native capability: mutex lock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn unlock(base: *mut u8, offset: usize) {
    if unsafe { pthread_mutex_unlock(base.add(offset).cast()) } != 0 {
        unsafe { barf(c"native capability: mutex unlock failed".as_ptr()) };
    }
}

#[inline]
fn end_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

// Note [Native capability handoff]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The capability lock protects its running Task and the returning and spare
// Task queues. A Task wakeup is sticky under its own lock. The capability
// becomes free before the selected Task is signalled.

unsafe fn give_capability_to_task(task: *mut u8) {
    unsafe {
        lock(task, TASK_LOCK);
        if !read::<bool>(task, TASK_WAKEUP) {
            write(task, TASK_WAKEUP, true);
            if pthread_cond_signal(task.add(TASK_COND).cast()) != 0 {
                barf(c"native capability: condition signal failed".as_ptr());
            }
        }
        unlock(task, TASK_LOCK);
    }
}

unsafe fn new_returning_task(cap: *mut u8, task: *mut u8) {
    unsafe {
        if !read::<*mut u8>(task, TASK_NEXT).is_null() {
            barf(c"native capability: returning Task has next link".as_ptr());
        }
        let tail = read::<*mut u8>(cap, CAP_RETURNING_TL);
        if tail.is_null() {
            write(cap, CAP_RETURNING_HD, task);
        } else {
            write(tail, TASK_NEXT, task);
        }
        write(cap, CAP_RETURNING_TL, task);
        AtomicU32::from_ptr(cap.add(CAP_N_RETURNING).cast()).fetch_add(1, Ordering::Relaxed);
    }
}

unsafe fn pop_returning_task(cap: *mut u8, task: *mut u8) {
    unsafe {
        let next = read::<*mut u8>(task, TASK_NEXT);
        write(cap, CAP_RETURNING_HD, next);
        if next.is_null() {
            write(cap, CAP_RETURNING_TL, ptr::null_mut::<u8>());
        }
        write(task, TASK_NEXT, ptr::null_mut::<u8>());
        AtomicU32::from_ptr(cap.add(CAP_N_RETURNING).cast()).fetch_sub(1, Ordering::Relaxed);
    }
}

#[inline]
unsafe fn run_queue_empty(cap: *mut u8) -> bool {
    unsafe { read::<*mut u8>(cap, CAP_RUN_HD) == end_queue() }
}

unsafe fn spark_pool_empty(cap: *mut u8) -> bool {
    unsafe {
        let pool = read::<*mut u8>(cap, CAP_SPARKS);
        let top = AtomicUsize::from_ptr(pool.add(SPARK_TOP).cast()).load(Ordering::Acquire);
        let bottom = AtomicUsize::from_ptr(pool.add(SPARK_BOTTOM).cast()).load(Ordering::Acquire);
        (bottom as isize).wrapping_sub(top as isize) <= 0
    }
}

unsafe fn pending_sync_frees_capability(cap: *mut u8) -> bool {
    unsafe {
        let sync = AtomicPtr::from_ptr(&raw mut pending_sync).load(Ordering::SeqCst);
        if sync.is_null() {
            return false;
        }
        if read::<u32>(sync, SYNC_TYPE) != SYNC_GC_PAR_VALUE as u32 {
            return true;
        }
        let idle = read::<*mut u8>(sync, SYNC_IDLE);
        let number = read::<u32>(cap, CAP_NO) as usize;
        idle.add(number).read() != 0
    }
}

/// Release a capability while its lock remains held.
///
/// # Safety
///
/// The caller must own `cap->lock`. `always_wakeup` is required when the
/// capability has no running Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseCapability_(cap: *mut u8, always_wakeup: bool) {
    unsafe {
        store_ptr(cap, CAP_RUNNING_TASK, ptr::null_mut(), Ordering::Relaxed);
        if AtomicU32::from_ptr(cap.add(CAP_N_RETURNING).cast()).load(Ordering::Relaxed) != 0 {
            give_capability_to_task(read(cap, CAP_RETURNING_HD));
            return;
        }
        if pending_sync_frees_capability(cap) {
            return;
        }

        let queue_empty = run_queue_empty(cap);
        if !queue_empty {
            let head = read::<*mut u8>(cap, CAP_RUN_HD);
            let bound = read::<*mut u8>(head, TSO_BOUND);
            if !bound.is_null() {
                give_capability_to_task(read(bound, INCALL_TASK));
                return;
            }
        }

        let spare = read::<*mut u8>(cap, CAP_SPARE_WORKERS);
        let state =
            AtomicUsize::from_ptr(ptr::addr_of!(sched_state).cast_mut()).load(Ordering::SeqCst);
        if spare.is_null() && (state < SCHED_SHUTTING_DOWN_VALUE || !queue_empty) {
            startWorkerTask(cap.cast());
            return;
        }

        let inbox_nonempty = read::<*mut u8>(cap, CAP_INBOX) != end_queue()
            || !read::<*mut u8>(cap, CAP_PUT_MVARS).is_null();
        let sparks_nonempty = !read::<bool>(cap, CAP_DISABLED) && !spark_pool_empty(cap);
        if (always_wakeup
            || !queue_empty
            || inbox_nonempty
            || sparks_nonempty
            || state >= SCHED_INTERRUPTING_VALUE
            || isIdleGcPending())
            && !spare.is_null()
        {
            give_capability_to_task(spare);
            return;
        }
        LAST_FREE_CAPABILITY.store(cap, Ordering::Relaxed);
    }
}

/// Release a capability held by the current Task.
///
/// # Safety
///
/// `cap` must be live and owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseCapability(cap: *mut u8) {
    unsafe {
        lock(cap, CAP_LOCK);
        releaseCapability_(cap, false);
        unlock(cap, CAP_LOCK);
    }
}

/// Release and wake a capability held by the current Task.
///
/// # Safety
///
/// `cap` must be live and owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseAndWakeupCapability(cap: *mut u8) {
    unsafe {
        lock(cap, CAP_LOCK);
        releaseCapability_(cap, true);
        unlock(cap, CAP_LOCK);
    }
}

unsafe fn find_capability_for_task(task: *mut u8) -> *mut u8 {
    unsafe {
        if n_numa_nodes != 1 || read::<u32>(task, TASK_NODE) != 0 {
            barf(c"native capability handoff: NUMA is not implemented".as_ptr());
        }
        let enabled = AtomicU32::from_ptr(ptr::addr_of!(enabled_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        if enabled == 0 {
            barf(c"native capability handoff: no enabled capability".as_ptr());
        }
        let preferred = read::<i32>(task, TASK_PREFERRED);
        if preferred >= 0 {
            return cap_at(preferred as usize % enabled);
        }
        let mut last = LAST_FREE_CAPABILITY.load(Ordering::Relaxed);
        // A later RTS initialization can replace every capability.
        // Compare pointer values before reading a cached capability.
        let mut current = false;
        for index in 0..enabled {
            if cap_at(index) == last {
                current = true;
                break;
            }
        }
        if !current {
            last = cap_at(0);
        }
        if load_ptr(last, CAP_RUNNING_TASK, Ordering::Relaxed).is_null() {
            return last;
        }
        for index in 0..enabled {
            let cap = cap_at(index);
            if load_ptr(cap, CAP_RUNNING_TASK, Ordering::Relaxed).is_null() {
                return cap;
            }
        }
        last
    }
}

unsafe fn wait_for_return_capability(task: *mut u8) -> *mut u8 {
    unsafe {
        loop {
            lock(task, TASK_LOCK);
            if !read::<bool>(task, TASK_WAKEUP)
                && pthread_cond_wait(task.add(TASK_COND).cast(), task.add(TASK_LOCK).cast()) != 0
            {
                barf(c"native capability: condition wait failed".as_ptr());
            }
            let cap = read::<*mut u8>(task, TASK_CAP);
            write(task, TASK_WAKEUP, false);
            unlock(task, TASK_LOCK);

            lock(cap, CAP_LOCK);
            if load_ptr(cap, CAP_RUNNING_TASK, Ordering::Relaxed).is_null() {
                let head = read::<*mut u8>(cap, CAP_RETURNING_HD);
                if head != task {
                    give_capability_to_task(head);
                    unlock(cap, CAP_LOCK);
                    continue;
                }
                store_ptr(cap, CAP_RUNNING_TASK, task, Ordering::Relaxed);
                pop_returning_task(cap, task);
                unlock(cap, CAP_LOCK);
                return cap;
            }
            unlock(cap, CAP_LOCK);
        }
    }
}

unsafe fn wait_for_worker_capability(task: *mut u8) -> *mut u8 {
    unsafe {
        loop {
            lock(task, TASK_LOCK);
            if !read::<bool>(task, TASK_WAKEUP)
                && pthread_cond_wait(task.add(TASK_COND).cast(), task.add(TASK_LOCK).cast()) != 0
            {
                barf(c"native capability: worker condition wait failed".as_ptr());
            }
            let cap = read::<*mut u8>(task, TASK_CAP);
            write(task, TASK_WAKEUP, false);
            unlock(task, TASK_LOCK);

            lock(cap, CAP_LOCK);
            if !load_ptr(cap, CAP_RUNNING_TASK, Ordering::Relaxed).is_null()
                || read::<*mut u8>(task, TASK_CAP) != cap
            {
                unlock(cap, CAP_LOCK);
                continue;
            }
            let incall = read::<*mut u8>(task, TASK_INCALL);
            if read::<*mut u8>(incall, INCALL_TSO).is_null() {
                let head = read::<*mut u8>(cap, CAP_SPARE_WORKERS);
                if head != task {
                    give_capability_to_task(head);
                    unlock(cap, CAP_LOCK);
                    continue;
                }
                write(cap, CAP_SPARE_WORKERS, read::<*mut u8>(task, TASK_NEXT));
                write(task, TASK_NEXT, ptr::null_mut::<u8>());
                write(
                    cap,
                    CAP_N_SPARE_WORKERS,
                    read::<u32>(cap, CAP_N_SPARE_WORKERS) - 1,
                );
            }
            store_ptr(cap, CAP_RUNNING_TASK, task, Ordering::Relaxed);
            unlock(cap, CAP_LOCK);
            return cap;
        }
    }
}

#[inline]
unsafe fn is_worker(task: *mut u8) -> bool {
    unsafe {
        read::<bool>(task, TASK_WORKER)
            && read::<*mut u8>(read(task, TASK_INCALL), INCALL_PREV_STACK).is_null()
    }
}

/// Release a capability until this Task can run again.
///
/// The caller owns `*cap_slot`. A parallel GC may run before the release.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn yieldCapability(
    cap_slot: *mut *mut u8,
    task: *mut u8,
    gc_allowed: bool,
) -> bool {
    unsafe {
        let mut cap = cap_slot.read();
        if gc_allowed {
            let sync = AtomicPtr::from_ptr(&raw mut pending_sync).load(Ordering::SeqCst);
            if !sync.is_null() && read::<u32>(sync, SYNC_TYPE) == SYNC_GC_PAR_VALUE as u32 {
                let idle = read::<*mut u8>(sync, SYNC_IDLE);
                if idle.add(read::<u32>(cap, CAP_NO) as usize).read() == 0 {
                    gcWorkerThread(cap);
                    if read::<*mut u8>(task, TASK_CAP) == cap {
                        return true;
                    }
                }
            }
        }

        write(task, TASK_WAKEUP, false);
        lock(cap, CAP_LOCK);
        let worker = is_worker(task);
        if worker {
            if read::<u32>(cap, CAP_N_SPARE_WORKERS) >= MAX_SPARE_WORKERS_VALUE as u32 {
                releaseCapability_(cap, false);
                workerTaskStop(task);
                unlock(cap, CAP_LOCK);
                shutdownThread();
            }
            write(task, TASK_NEXT, read::<*mut u8>(cap, CAP_SPARE_WORKERS));
            write(cap, CAP_SPARE_WORKERS, task);
            write(
                cap,
                CAP_N_SPARE_WORKERS,
                read::<u32>(cap, CAP_N_SPARE_WORKERS) + 1,
            );
        }
        releaseCapability_(cap, false);
        if worker || !read::<*mut u8>(read(task, TASK_INCALL), INCALL_TSO).is_null() {
            unlock(cap, CAP_LOCK);
            cap = wait_for_worker_capability(task);
        } else {
            new_returning_task(cap, task);
            unlock(cap, CAP_LOCK);
            cap = wait_for_return_capability(task);
        }
        cap_slot.write(cap);
        false
    }
}

/// Wait until a Task owns a capability.
///
/// # Safety
///
/// `out` must point to a capability slot. `task` must belong to this OS
/// thread and have an active in-call frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn waitForCapability(out: *mut *mut u8, task: *mut u8) {
    unsafe {
        let mut cap = out.read();
        if cap.is_null() {
            cap = find_capability_for_task(task);
            write(task, TASK_CAP, cap);
        } else if read::<*mut u8>(task, TASK_CAP) != cap {
            barf(c"native capability: Task capability changed".as_ptr());
        }
        lock(cap, CAP_LOCK);
        if load_ptr(cap, CAP_RUNNING_TASK, Ordering::Relaxed).is_null() {
            store_ptr(cap, CAP_RUNNING_TASK, task, Ordering::Relaxed);
            unlock(cap, CAP_LOCK);
        } else {
            new_returning_task(cap, task);
            unlock(cap, CAP_LOCK);
            cap = wait_for_return_capability(task);
        }
        out.write(cap);
    }
}

/// Yield the current OS thread to the scheduler.
#[unsafe(no_mangle)]
pub extern "C" fn yieldThread() {
    unsafe {
        sched_yield();
    }
}

/// Start a bound in-call and acquire a capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_lock() -> *mut u8 {
    unsafe {
        let task = newBoundTask();
        if read::<bool>(task, TASK_RUNNING_FINALIZERS) {
            errorBelch(c"error: a C finalizer called back into Haskell.".as_ptr());
            stg_exit(1);
        }
        if AtomicPtr::from_ptr(&raw mut rts_pausing_task).load(Ordering::Relaxed) == task.cast() {
            errorBelch(c"error: rts_lock: The RTS is already paused by this thread.".as_ptr());
            stg_exit(1);
        }
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        cap
    }
}

/// Release a capability and exit the bound in-call under its lock.
///
/// # Safety
///
/// The current Task must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_unlock(cap: *mut u8) {
    unsafe {
        lock(cap, CAP_LOCK);
        releaseCapability_(cap, false);
        exitMyTask();
        unlock(cap, CAP_LOCK);
    }
}
