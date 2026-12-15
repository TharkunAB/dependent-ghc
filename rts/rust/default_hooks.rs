#![no_std]

use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn ghc_rust_rts_opts_suggestions() -> c_int;
    fn ghc_rust_rts_opts_all() -> c_int;
    fn ghc_rust_stack_overflow_hook(size: usize, suggestions: c_int, all_options: c_int);
    fn ghc_rust_out_of_heap_hook(size: usize, suggestions: c_int, all_options: c_int);
    fn ghc_rust_malloc_fail_hook(size: usize, message: *const c_char, stream: *mut c_void);
    fn debugBelch(format: *const c_char, ...);
    static mut stderr: *mut c_void;
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_flag_defaults_hook() {}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_on_exit_hook() {}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stack_overflow_default_hook(stack_size: usize) {
    unsafe {
        ghc_rust_stack_overflow_hook(
            stack_size,
            ghc_rust_rts_opts_suggestions(),
            ghc_rust_rts_opts_all(),
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_out_of_heap_default_hook(_request_size: usize, heap_size: usize) {
    unsafe {
        ghc_rust_out_of_heap_hook(
            heap_size,
            ghc_rust_rts_opts_suggestions(),
            ghc_rust_rts_opts_all(),
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_malloc_fail_default_hook(size: usize, message: *const c_char) {
    unsafe { ghc_rust_malloc_fail_hook(size, message, stderr) }
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_long_gc_sync_hook(_capability: u32, _time: i64) {}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_long_gc_sync_end_hook(time: i64) {
    unsafe { debugBelch(c"Warning: waited %luus for GC sync\n".as_ptr(), time / 1000) }
}

// Let a static client replace any default hook with its own strong symbol.
core::arch::global_asm!(
    ".weak FlagDefaultsHook",
    ".set FlagDefaultsHook, ghc_rust_flag_defaults_hook",
    ".weak OnExitHook",
    ".set OnExitHook, ghc_rust_on_exit_hook",
    ".weak StackOverflowHook",
    ".set StackOverflowHook, ghc_rust_stack_overflow_default_hook",
    ".weak OutOfHeapHook",
    ".set OutOfHeapHook, ghc_rust_out_of_heap_default_hook",
    ".weak MallocFailHook",
    ".set MallocFailHook, ghc_rust_malloc_fail_default_hook",
    ".weak LongGCSync",
    ".set LongGCSync, ghc_rust_long_gc_sync_hook",
    ".weak LongGCSyncEnd",
    ".set LongGCSyncEnd, ghc_rust_long_gc_sync_end_hook",
);
