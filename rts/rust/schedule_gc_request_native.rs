#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;

unsafe extern "C" {
    fn newBoundTask() -> *mut c_void;
    fn waitForCapability(cap: *mut *mut c_void, task: *mut c_void);
    fn ghc_rust_schedule_do_gc(
        cap: *mut *mut c_void,
        task: *mut c_void,
        force_major: bool,
        overflow: bool,
        deadlock: bool,
        nonconcurrent: bool,
    );
    fn releaseCapability(cap: *mut c_void);
    fn exitMyTask();
}

// Note [Explicit GC requests]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The caller can already own a Task that is suspended on a capability.
// Use a fresh bound Task for the request. Release the acquired capability
// before ending that Task.

unsafe fn perform_gc(force_major: bool, deadlock: bool, nonconcurrent: bool) {
    unsafe {
        let task = newBoundTask();
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        ghc_rust_schedule_do_gc(
            &raw mut cap,
            task,
            force_major,
            false,
            deadlock,
            nonconcurrent,
        );
        releaseCapability(cap);
        exitMyTask();
    }
}

/// Request a collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performGC() {
    unsafe { perform_gc(false, false, false) }
}

/// Request a major collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performMajorGC() {
    unsafe { perform_gc(true, false, false) }
}

/// Request a blocking major collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performBlockingMajorGC() {
    unsafe { perform_gc(true, false, true) }
}

/// Request a major collection with deadlock detection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performDeadlockDetection() {
    unsafe { perform_gc(true, true, false) }
}
