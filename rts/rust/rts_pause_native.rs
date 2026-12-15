#![no_std]

use core::ffi::{c_char, c_int, c_void};
#[cfg(ghc_rts_threaded)]
use core::ptr;
#[cfg(ghc_rts_threaded)]
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};

include!(env!("CAPS_RESIZE_NATIVE_LAYOUT_RS"));

#[cfg(ghc_rts_threaded)]
static MARK_PAUSE_LOCK: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
    fn ghc_rust_rts_pause_token_capability(token: *const *mut c_void) -> *mut c_void;
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" {
    static RtsFlags: u8;
    static mut rts_pausing_task: *mut c_void;
    static n_capabilities: u32;
    fn getMyTask() -> *mut c_void;
    fn ghc_rust_get_capability(index: u32) -> *mut u8;
    fn ghc_rust_stop_all_capabilities(cap_slot: *mut *mut u8, task: *mut u8) -> u32;
    fn ghc_rust_release_all_capabilities(count: u32, keep_cap: *mut u8, task: *mut u8);
    fn ghc_rust_rts_pause(
        task: *mut c_void,
        pausing_task: *mut *mut c_void,
        cap_slot: *mut *mut c_void,
        owns_cap: bool,
        in_haskell: bool,
        block_mark: unsafe extern "C" fn(),
        stop_all: unsafe extern "C" fn(*mut *mut c_void, *mut c_void) -> u32,
    ) -> *mut c_void;
    fn ghc_rust_rts_resume(
        task: *mut c_void,
        pausing_task: *mut *mut c_void,
        token: *mut c_void,
        n_caps: u32,
        release_all: unsafe extern "C" fn(u32, *mut c_void, *mut c_void),
    );
    fn ghc_rust_rts_is_paused(pausing_task: *const *mut c_void) -> bool;
    fn sched_yield() -> c_int;
}

#[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
unsafe extern "C" {
    static mut concurrent_worker_state: u32;
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[cfg(ghc_rts_threaded)]
#[inline]
fn use_nonmoving() -> bool {
    unsafe { read::<bool>(&raw const RtsFlags, FLAGS_USE_NONMOVING) }
}

/*
Note [Native RTS pause barrier]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The current native nonmoving collector has no concurrent mark worker. Hold a
mark barrier while the RTS is paused, and wait if a worker is already marked
running. A future concurrent worker must acquire this barrier before it starts
marking and release it after it marks the worker idle.
*/
#[cfg(ghc_rts_threaded)]
fn block_nonmoving_mark() {
    while MARK_PAUSE_LOCK
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        unsafe { sched_yield() };
    }
    #[cfg(not(ghc_rts_profiling))]
    while unsafe { AtomicU32::from_ptr(&raw mut concurrent_worker_state).load(Ordering::Acquire) }
        == 1
    {
        unsafe { sched_yield() };
    }
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" fn block_mark() {
    if use_nonmoving() {
        block_nonmoving_mark();
    }
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" fn stop_all(cap_slot: *mut *mut c_void, task: *mut c_void) -> u32 {
    unsafe { ghc_rust_stop_all_capabilities(cap_slot.cast(), task.cast()) }
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" fn release_all(count: u32, keep_cap: *mut c_void, task: *mut c_void) {
    unsafe { ghc_rust_release_all_capabilities(count, keep_cap.cast(), task.cast()) }
}

/// Get the capability that the pause token owns.
///
/// # Safety
///
/// `token` is live until `rts_resume` consumes it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pauseTokenCapability(token: *const *mut c_void) -> *mut c_void {
    unsafe { ghc_rust_rts_pause_token_capability(token) }
}

/// Stop every capability until the current OS thread resumes the RTS.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_pause() -> *mut c_void {
    unsafe {
        let task = getMyTask();
        let cap = read::<*mut u8>(task.cast(), TASK_CAP);
        let owns_cap = !cap.is_null()
            && AtomicPtr::from_ptr(cap.add(CAP_RUNNING_TASK).cast::<*mut u8>())
                .load(Ordering::Relaxed)
                == task.cast();
        let in_haskell = owns_cap && read::<bool>(cap, CAP_IN_HASKELL);
        let mut acquired = ptr::null_mut();
        ghc_rust_rts_pause(
            task,
            &raw mut rts_pausing_task,
            &raw mut acquired,
            owns_cap,
            in_haskell,
            block_mark,
            stop_all,
        )
    }
}

/// Resume the RTS on the OS thread that paused it.
///
/// # Safety
///
/// `token` is the live token returned by `rts_pause` on this thread.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_resume(token: *mut c_void) {
    unsafe {
        let task = getMyTask();
        let paused = AtomicPtr::from_ptr(&raw mut rts_pausing_task).load(Ordering::Relaxed);
        if paused.is_null() {
            errorBelch(
                c"error: %s: the rts is not paused. Did you forget to call rts_pause?".as_ptr(),
                c"rts_resume".as_ptr(),
            );
            stg_exit(1);
        }
        if paused != task {
            errorBelch(
                c"error: %s: called from a different OS thread than rts_pause.".as_ptr(),
                c"rts_resume".as_ptr(),
            );
            stg_exit(1);
        }
        let count =
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed);
        for index in 0..count {
            let cap = ghc_rust_get_capability(index);
            if read::<*mut u8>(cap, CAP_RUNNING_TASK) != task.cast() {
                errorBelch(c"error: %s: the pausing thread does not own all capabilities.\n   Have you manually released a capability after calling rts_pause?".as_ptr(), c"rts_resume".as_ptr());
                stg_exit(1);
            }
        }
        ghc_rust_rts_resume(task, &raw mut rts_pausing_task, token, count, release_all);
        if use_nonmoving() {
            MARK_PAUSE_LOCK.store(false, Ordering::Release);
        }
    }
}

/// Report whether any OS thread has paused the RTS.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_isPaused() -> bool {
    unsafe { ghc_rust_rts_is_paused(&raw const rts_pausing_task) }
}

#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_pause() -> *mut c_void {
    unsafe {
        errorBelch(c"Warning: Pausing the RTS is only possible for multithreaded RTS.".as_ptr());
        stg_exit(1)
    }
}

#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_resume(_token: *mut c_void) {
    unsafe {
        errorBelch(c"Warning: Resuming the RTS is only possible for multithreaded RTS.".as_ptr());
        stg_exit(1)
    }
}

#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_isPaused() -> bool {
    unsafe {
        errorBelch(
            c"Warning: Pausing/Resuming the RTS is only possible for multithreaded RTS.".as_ptr(),
        )
    };
    false
}
