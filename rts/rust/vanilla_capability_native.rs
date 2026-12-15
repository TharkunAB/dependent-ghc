#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut rts_pausing_task: *mut c_void = ptr::null_mut();

unsafe extern "C" {
    static mut MainCapability: u8;
    fn newBoundTask() -> *mut u8;
    fn exitMyTask();
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
    fn barf(format: *const c_char, ...) -> !;
    fn sched_yield() -> c_int;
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
fn main_capability() -> *mut u8 {
    (&raw mut MainCapability).cast()
}

// Note [Vanilla capability ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The vanilla RTS has one capability. Its Task owns that capability while it
// runs Haskell code. A safe foreign call leaves the Task on the suspended
// list. The same OS thread resumes it after the call returns.

/// Assign the single capability to a bound Task.
///
/// # Safety
///
/// `out` and `task` must point to live storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn waitForCapability(out: *mut *mut u8, task: *mut u8) {
    unsafe {
        let cap = main_capability();
        write(cap, CAP_RUNNING_TASK, task);
        write(task, TASK_CAP, cap);
        out.write(cap);
    }
}

/// Release a capability in the vanilla RTS.
///
/// # Safety
///
/// The caller must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseCapability(_cap: *mut u8) {}

/// Release a capability and request a wakeup in the vanilla RTS.
///
/// # Safety
///
/// The caller must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseAndWakeupCapability(_cap: *mut u8) {}

/// Release a capability while its lock is held in the vanilla RTS.
///
/// # Safety
///
/// The caller must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn releaseCapability_(_cap: *mut u8, _always_wakeup: bool) {}

/// Yield the current OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn yieldThread() {
    unsafe {
        sched_yield();
    }
}

/// Create a bound Task and assign the single capability to it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_lock() -> *mut u8 {
    unsafe {
        let task = newBoundTask();
        if read::<bool>(task, TASK_RUNNING_FINALIZERS) {
            errorBelch(c"error: a C finalizer called back into Haskell.".as_ptr());
            stg_exit(1);
        }
        if rts_pausing_task == task.cast() {
            errorBelch(c"error: rts_lock: The RTS is already paused by this thread.".as_ptr());
            stg_exit(1);
        }
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        cap
    }
}

/// End a bound Task after it leaves the single capability.
///
/// # Safety
///
/// `cap` must be the main capability owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_unlock(cap: *mut u8) {
    unsafe {
        if cap != main_capability() {
            barf(c"rts_unlock: invalid vanilla capability".as_ptr());
        }
        exitMyTask();
    }
}
