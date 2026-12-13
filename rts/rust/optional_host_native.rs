#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;

include!(env!("OPTIONAL_HOST_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    fn barf(format: *const c_char, ...) -> !;
}

fn require_no_heap_profile() {
    let enabled = unsafe {
        (&raw const RtsFlags)
            .cast::<u8>()
            .add(FLAGS_DO_HEAP_PROF)
            .cast::<u32>()
            .read()
            != 0
    };
    if enabled {
        unsafe { barf(c"native Rust RTS: heap profiling is not implemented".as_ptr()) };
    }
}

fn trace_ticky_enabled() -> bool {
    unsafe {
        (&raw const RtsFlags)
            .cast::<u8>()
            .add(FLAGS_TRACE_TICKY)
            .cast::<bool>()
            .read()
    }
}

// Note [Unavailable host facilities]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// This build has no libdw. Match the default C RTS behavior for that
// configuration. The C layout probe rejects a build with libdw. Heap
// profiling and ticky event sampling fail when requested.

#[unsafe(no_mangle)]
pub extern "C" fn backtraceFree(_backtrace: *mut c_void) {}

#[unsafe(no_mangle)]
pub extern "C" fn libdwGetBacktrace(_session: *mut c_void) -> *mut c_void {
    ptr::null_mut()
}

#[unsafe(no_mangle)]
pub extern "C" fn libdwLookupLocation(
    _session: *mut c_void,
    _location: *mut c_void,
    _pc: *mut c_void,
) -> c_int {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn libdwPoolInit() {}

#[unsafe(no_mangle)]
pub extern "C" fn libdwPoolTake() -> *mut c_void {
    ptr::null_mut()
}

#[unsafe(no_mangle)]
pub extern "C" fn libdwPoolRelease(_session: *mut c_void) {}

#[unsafe(no_mangle)]
pub extern "C" fn libdwPoolClear() {}

#[unsafe(no_mangle)]
pub extern "C" fn requestTickyCounterSamples() {
    if trace_ticky_enabled() {
        unsafe { barf(c"native Rust RTS: ticky event samples are not implemented".as_ptr()) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn initHeapProfiling() {
    require_no_heap_profile();
}

#[unsafe(no_mangle)]
pub extern "C" fn endHeapProfiling() {
    require_no_heap_profile();
}

#[unsafe(no_mangle)]
pub extern "C" fn freeHeapProfiling() {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_heap_census() {
    unsafe { barf(c"native Rust RTS: heap profiling is not implemented".as_ptr()) };
}
