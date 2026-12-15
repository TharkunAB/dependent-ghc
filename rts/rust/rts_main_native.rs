#![no_std]

use core::ffi::{c_char, c_int, c_void};

include!(env!("RTS_MAIN_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_rts_check_sched_status(
        site: *const c_char,
        cap: *mut c_void,
        status: *const c_int,
        threaded: bool,
    );
}

/// Read the result of the current bound task.
///
/// # Safety
///
/// `cap` must own a running task with an active incall.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_getSchedStatus(cap: *const u8) -> c_int {
    unsafe {
        let task = cap.add(CAP_RUNNING_TASK).cast::<*const u8>().read();
        let incall = task.add(TASK_INCALL).cast::<*const u8>().read();
        incall.add(INCALL_STATUS).cast::<c_int>().read()
    }
}

/// Report a failed result from the current bound task.
///
/// # Safety
///
/// `site` must be a C string. `cap` must own a running task with an incall.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_checkSchedStatus(site: *const c_char, cap: *mut u8) {
    unsafe {
        let task = cap.add(CAP_RUNNING_TASK).cast::<*const u8>().read();
        let incall = task.add(TASK_INCALL).cast::<*const u8>().read();
        ghc_rust_rts_check_sched_status(
            site,
            cap.cast(),
            incall.add(INCALL_STATUS).cast(),
            cfg!(ghc_rts_threaded),
        );
    }
}
