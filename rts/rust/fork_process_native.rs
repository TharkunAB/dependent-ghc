#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("FORK_PROCESS_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut capabilities: *mut *mut u8;
    static mut generations: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static mut sched_mutex: u8;
    static mut sm_mutex: u8;
    static mut stable_ptr_mutex: u8;
    static mut stable_name_mutex: u8;
    static mut ghc_hs_iface: *mut u8;
    fn newBoundTask() -> *mut u8;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn ghc_rust_stop_all_capabilities(cap: *mut *mut u8, task: *mut u8) -> u32;
    fn ghc_rust_task_fork_prepare();
    fn ghc_rust_task_fork_parent();
    fn ghc_rust_task_fork_child(task: *mut u8);
    fn releaseCapability_(cap: *mut u8, wakeup: bool);
    fn releaseCapability(cap: *mut u8);
    fn exitMyTask();
    fn fork() -> c_int;
    fn __errno_location() -> *mut c_int;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_init(mutex: *mut c_void, attributes: *const c_void) -> c_int;
    fn stablePtrLock();
    fn stablePtrUnlock();
    fn stableNameLock();
    fn stableNameUnlock();
    fn resetChildProcessStats();
    fn resetTracing();
    fn deleteThread(tso: *mut u8);
    fn appendToRunQueue(cap: *mut u8, tso: *mut u8);
    fn freeCapabilityIOManager(manager: *mut u8);
    fn initCapabilityIOManager(manager: *mut u8);
    fn initTimer();
    fn restartIOManager(manager: *mut u8, cap: *mut *mut u8);
    fn unpauseTimer();
    fn rts_checkSchedStatus(site: *const c_char, cap: *mut u8);
    fn rts_unlock(cap: *mut u8);
    fn shutdownHaskellAndExit(status: c_int, fast_exit: c_int) -> !;
    fn deRefStablePtr(stable: *mut c_void) -> *mut c_void;
    fn getStablePtr(closure: *mut c_void) -> *mut c_void;
    fn ghc_rust_rts_eval_stable_io(
        cap: *mut *mut c_void,
        closure: *mut c_void,
        result: *mut *mut c_void,
        stack_size: usize,
        run_main: *mut c_void,
        flags_offset: usize,
        flags_mask: u32,
    );
    fn rts_getSchedStatus(cap: *mut u8) -> c_int;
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
unsafe fn cap_at(index: u32) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index as usize)).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn lock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_lock(mutex) } != 0 {
        unsafe { barf(c"forkProcess: mutex lock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn unlock(mutex: *mut c_void) {
    if unsafe { pthread_mutex_unlock(mutex) } != 0 {
        unsafe { barf(c"forkProcess: mutex unlock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn reset_mutex(mutex: *mut c_void) {
    if unsafe { pthread_mutex_init(mutex, ptr::null()) } != 0 {
        unsafe { barf(c"forkProcess: mutex reset failed".as_ptr()) };
    }
}

unsafe fn lock_for_fork(task: *mut u8, count: u32) {
    unsafe {
        lock((&raw mut sched_mutex).cast());
        lock((&raw mut sm_mutex).cast());
        stablePtrLock();
        stableNameLock();
        for index in 0..count {
            lock(cap_at(index).add(CAP_LOCK).cast());
        }
        lock(task.add(TASK_LOCK).cast());
        ghc_rust_task_fork_prepare();
    }
}

unsafe fn unlock_after_parent_fork(task: *mut u8, count: u32) {
    unsafe {
        unlock((&raw mut sched_mutex).cast());
        unlock((&raw mut sm_mutex).cast());
        stablePtrUnlock();
        stableNameUnlock();
        unlock(task.add(TASK_LOCK).cast());
        ghc_rust_task_fork_parent();
        for index in 0..count {
            let cap = cap_at(index);
            releaseCapability_(cap, false);
            unlock(cap.add(CAP_LOCK).cast());
        }
    }
}

unsafe fn delete_threads_after_fork() {
    unsafe {
        let generations_count = read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS);
        let end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        for index in 0..generations_count as usize {
            let generation = generations.add(index * GEN_BYTES);
            let mut tso = read::<*mut u8>(generation, GEN_THREADS);
            while tso != end {
                let next = read::<*mut u8>(tso, TSO_GLOBAL_LINK);
                let blocked = read::<u32>(tso, TSO_WHY_BLOCKED) as usize;
                if blocked == BLOCKED_ON_CCALL_VALUE
                    || blocked == BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE
                {
                    write(tso, TSO_WHAT_NEXT, THREAD_KILLED_VALUE as u16);
                    appendToRunQueue(read(tso, TSO_CAP), tso);
                    AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
                        .store(NOT_BLOCKED_VALUE as u32, Ordering::Release);
                } else {
                    deleteThread(tso);
                }
                write(tso, TSO_BOUND, ptr::null_mut::<u8>());
                tso = next;
            }
        }
    }
}

unsafe fn reset_capability_after_fork(cap: *mut u8, task: *mut u8) {
    unsafe {
        let end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        write(cap, CAP_RUN_HD, end);
        write(cap, CAP_RUN_TL, end);
        write(cap, CAP_N_RUN, 0u32);
        let manager = read::<*mut u8>(cap, CAP_IOMGR);
        freeCapabilityIOManager(manager);
        initCapabilityIOManager(manager);
        write(cap, CAP_SUSPENDED_CCALLS, ptr::null_mut::<u8>());
        write(cap, CAP_N_SUSPENDED_CCALLS, 0u32);
        write(cap, CAP_SPARE_WORKERS, ptr::null_mut::<u8>());
        write(cap, CAP_N_SPARE_WORKERS, 0u32);
        write(cap, CAP_RETURNING_HD, ptr::null_mut::<u8>());
        write(cap, CAP_RETURNING_TL, ptr::null_mut::<u8>());
        write(cap, CAP_N_RETURNING, 0u32);
        if read::<u32>(cap, CAP_NO) != 0 {
            write(task, TASK_CAP, cap);
            releaseCapability(cap);
        }
    }
}

// Note [Native fork child]
// ~~~~~~~~~~~~~~~~~~~~~~~~
// The parent holds every capability and RTS lock when it forks. The child
// resets those locks because the other OS threads no longer exist. It kills
// their Haskell threads, discards their Tasks, and starts a fresh I/O manager.

/// Fork a child that runs the supplied stable-pointer I/O action.
///
/// # Safety
///
/// `entry` must be a live stable pointer to an I/O action.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn forkProcess(entry: *mut c_void) -> c_int {
    unsafe {
        let task = newBoundTask();
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        let count = ghc_rust_stop_all_capabilities(&raw mut cap, task);
        lock_for_fork(task, count);
        let pid = fork();
        let fork_errno = *__errno_location();
        if pid != 0 {
            unlock_after_parent_fork(task, count);
            exitMyTask();
            *__errno_location() = fork_errno;
            return pid;
        }

        resetChildProcessStats();
        reset_mutex((&raw mut sched_mutex).cast());
        reset_mutex((&raw mut sm_mutex).cast());
        reset_mutex((&raw mut stable_ptr_mutex).cast());
        reset_mutex((&raw mut stable_name_mutex).cast());
        for index in 0..count {
            reset_mutex(cap_at(index).add(CAP_LOCK).cast());
        }
        resetTracing();
        delete_threads_after_fork();
        ghc_rust_task_fork_child(task);
        for index in 0..count {
            reset_capability_after_fork(cap_at(index), task);
        }
        for index in 0..read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS) as usize {
            let generation = generations.add(index * GEN_BYTES);
            write(
                generation,
                GEN_THREADS,
                (&raw const stg_END_TSO_QUEUE_closure).cast_mut(),
            );
        }
        cap = cap_at(0);
        write(task, TASK_CAP, cap);
        initTimer();
        restartIOManager(read(cap, CAP_IOMGR), &raw mut cap);
        unpauseTimer();
        rts_evalStableIOMain(&raw mut cap, entry, ptr::null_mut());
        rts_checkSchedStatus(c"forkProcess".as_ptr(), cap);
        rts_unlock(cap);
        shutdownHaskellAndExit(0, 0);
    }
}

/// Evaluate the child action under GHC's top-level handler.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalStableIOMain(
    cap: *mut *mut u8,
    stable: *mut c_void,
    result: *mut *mut c_void,
) {
    unsafe {
        let closure = deRefStablePtr(stable);
        let wrapper = read::<*mut c_void>(ghc_hs_iface, IFACE_RUN_MAIN);
        let mut value = ptr::null_mut();
        ghc_rust_rts_eval_stable_io(
            cap.cast(),
            closure,
            &raw mut value,
            read::<u32>(&raw const RtsFlags, FLAGS_INITIAL_STACK) as usize,
            wrapper,
            TSO_FLAGS,
            (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32,
        );
        if rts_getSchedStatus(cap.read()) == STATUS_SUCCESS_VALUE as c_int && !result.is_null() {
            if value.is_null() {
                barf(c"rts_evalStableIOMain: missing successful result".as_ptr());
            }
            result.write(getStablePtr(value));
        }
    }
}
