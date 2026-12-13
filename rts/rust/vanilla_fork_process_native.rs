#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut MainCapability: u8;
    static mut generations: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static mut ghc_hs_iface: *mut u8;
    fn newBoundTask() -> *mut u8;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn exitMyTask();
    fn fork() -> c_int;
    fn __errno_location() -> *mut c_int;
    fn resetChildProcessStats();
    fn deleteThread(tso: *mut u8);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn ghc_rust_task_fork_child(task: *mut c_void);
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
fn end_queue() -> *mut u8 {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
}

unsafe fn delete_threads_after_fork() {
    unsafe {
        let count = read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS) as usize;
        for index in 0..count {
            let generation = generations.add(index * GENERATION_BYTES);
            let mut tso = read::<*mut u8>(generation, GEN_THREADS);
            while tso != end_queue() {
                let next = read::<*mut u8>(tso, TSO_GLOBAL_LINK);
                let blocked = read::<u32>(tso, TSO_WHY_BLOCKED) as usize;
                if blocked == BLOCKED_ON_CCALL_VALUE
                    || blocked == BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE
                {
                    write(tso, TSO_WHAT_NEXT, THREAD_KILLED_VALUE as u16);
                    appendToRunQueue(read::<*mut u8>(tso, TSO_CAP).cast(), tso.cast());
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

/// Fork a child that runs the supplied stable-pointer I/O action.
///
/// # Safety
///
/// `entry` must be a live stable pointer to an I/O action.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn forkProcess(entry: *mut c_void) -> c_int {
    unsafe {
        if n_capabilities != 1 {
            barf(c"forkProcess: vanilla RTS requires one capability".as_ptr());
        }
        let task = newBoundTask();
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        let pid = fork();
        let fork_errno = *__errno_location();
        if pid != 0 {
            exitMyTask();
            *__errno_location() = fork_errno;
            return pid;
        }

        resetChildProcessStats();
        delete_threads_after_fork();
        ghc_rust_task_fork_child(task.cast());

        cap = (&raw mut MainCapability).cast();
        write(cap, CAP_RUN_HD, end_queue());
        write(cap, CAP_RUN_TL, end_queue());
        write(cap, CAP_N_RUN, 0u32);
        let manager = read::<*mut u8>(cap, CAP_IOMGR);
        freeCapabilityIOManager(manager);
        initCapabilityIOManager(manager);
        write(cap, CAP_SUSPENDED_CCALLS, ptr::null_mut::<u8>());
        write(cap, CAP_N_SUSPENDED_CCALLS, 0u32);
        write(task, TASK_CAP, cap);

        let count = read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS) as usize;
        for index in 0..count {
            let generation = generations.add(index * GENERATION_BYTES);
            write(generation, GEN_THREADS, end_queue());
        }
        initTimer();
        restartIOManager(manager, &raw mut cap);
        unpauseTimer();
        rts_evalStableIOMain(&raw mut cap, entry, ptr::null_mut());
        rts_checkSchedStatus(c"forkProcess".as_ptr(), cap);
        rts_unlock(cap);
        shutdownHaskellAndExit(0, 0);
    }
}

/// Evaluate the fork child's action under the top-level handler.
///
/// # Safety
///
/// `cap` must point to a capability owned by the current Task.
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
