#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};

include!(env!("THREAD_LABEL_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_make_thread_label(
        cap: *mut c_void,
        text: *const c_char,
        ccs: *mut c_void,
        payload_offset: usize,
    ) -> *mut c_void;
    fn ghc_rust_label_thread(
        slot: *mut *mut c_void,
        cap: *mut c_void,
        tso: *mut c_void,
        label: *mut c_void,
        barrier_possible: c_int,
    );
}

/// Copy a C string into a heap byte array and assign it to a thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setThreadLabel(cap: *mut c_void, tso: *mut c_void, text: *const c_char) {
    unsafe {
        let ccs = cap.cast::<u8>().add(CAP_CCCS).cast::<*mut c_void>().read();
        let array = ghc_rust_make_thread_label(cap, text, ccs, ARR_PAYLOAD);
        if !array.is_null() {
            labelThread(cap, tso, array);
        }
    }
}

/// Publish a thread label after recording the old label for GC.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn labelThread(cap: *mut c_void, tso: *mut c_void, label: *mut c_void) {
    unsafe {
        ghc_rust_label_thread(
            tso.cast::<u8>().add(TSO_LABEL).cast(),
            cap,
            tso,
            label,
            cfg!(ghc_rts_threaded) as c_int,
        );
    }
}
