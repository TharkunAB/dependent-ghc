#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static RtsFlags: u8;
    static mut MainCapability: u8;
    static mut generations: *mut u8;
    static sched_state: AtomicUsize;
    fn newBoundTask() -> *mut u8;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn exitMyTask();
    fn ghc_rust_schedule_do_gc(
        cap_slot: *mut *mut u8,
        task: *mut u8,
        force_major: bool,
        overflow: bool,
        deadlock: bool,
        nonconcurrent: bool,
    );
    fn throwToSingleThreaded(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
    fn freeCapabilityIOManager(manager: *mut u8);
    fn stgFree(pointer: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

/// Delete a TSO unless it is executing a foreign call.
///
/// # Safety
///
/// The caller must own the TSO or the only capability.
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

/// Delete all TSOs during the final major collection.
///
/// # Safety
///
/// The current Task must own the only capability.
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

/// Drain capabilities after the final collection.
///
/// The vanilla RTS has no worker Tasks or capability handoff.
#[unsafe(no_mangle)]
pub extern "C" fn shutdownCapabilities(_task: *mut u8, _safe: bool) {}

/// Request the final major collection and end the shutdown Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitScheduler(wait_foreign: bool) {
    unsafe {
        let task = newBoundTask();
        if sched_state.load(Ordering::SeqCst) < SCHED_SHUTTING_DOWN_VALUE {
            sched_state.store(SCHED_INTERRUPTING_VALUE, Ordering::SeqCst);
            let mut cap = ptr::null_mut();
            waitForCapability(&raw mut cap, task);
            ghc_rust_schedule_do_gc(&raw mut cap, task, true, false, false, true);
        }
        if sched_state.load(Ordering::SeqCst) != SCHED_SHUTTING_DOWN_VALUE {
            barf(c"exitScheduler: final GC did not stop the scheduler".as_ptr());
        }
        shutdownCapabilities(task, wait_foreign);
        exitMyTask();
    }
}

/// Free allocations owned by the single capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeCapabilities() {
    unsafe {
        let cap = (&raw mut MainCapability).cast::<u8>();
        let manager = read::<*mut u8>(cap, CAP_IOMGR);
        freeCapabilityIOManager(manager);
        stgFree(manager.cast());
        stgFree(read::<*mut c_void>(cap, CAP_MUT_LISTS));
        stgFree(read::<*mut c_void>(cap, CAP_SAVED_MUT_LISTS));
        let segments = read::<*mut c_void>(cap, CAP_CURRENT_SEGMENTS);
        if !segments.is_null() {
            stgFree(segments);
        }
    }
}
