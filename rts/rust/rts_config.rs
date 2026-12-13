use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;

#[repr(C)]
#[derive(Clone, Copy)]
struct RtsConfig {
    rts_opts_enabled: c_int,
    rts_opts_suggestions: i64,
    rts_opts: *const c_char,
    rts_hs_main: i64,
    keep_cafs: i64,
    eventlog_writer: *const c_void,
    defaults_hook: Option<unsafe extern "C" fn()>,
    on_exit_hook: Option<unsafe extern "C" fn()>,
    stack_overflow_hook: Option<unsafe extern "C" fn(usize)>,
    out_of_heap_hook: Option<unsafe extern "C" fn(usize, usize)>,
    malloc_fail_hook: Option<unsafe extern "C" fn(usize, *const c_char)>,
    gc_done_hook: Option<unsafe extern "C" fn(*const c_void)>,
    long_gc_sync: Option<unsafe extern "C" fn(u32, i64)>,
    long_gc_sync_end: Option<unsafe extern "C" fn(i64)>,
}

const _: () = {
    assert!(size_of::<RtsConfig>() == 112);
    assert!(offset_of!(RtsConfig, rts_opts_suggestions) == 8);
    assert!(offset_of!(RtsConfig, rts_opts) == 16);
    assert!(offset_of!(RtsConfig, eventlog_writer) == 40);
    assert!(offset_of!(RtsConfig, defaults_hook) == 48);
    assert!(offset_of!(RtsConfig, long_gc_sync_end) == 104);
};

unsafe impl Sync for RtsConfig {}

unsafe extern "C" {
    fn printf(format: *const c_char, ...) -> c_int;
    fn FlagDefaultsHook();
    fn OnExitHook();
    fn StackOverflowHook(stack_size: usize);
    fn OutOfHeapHook(request_size: usize, heap_size: usize);
    fn MallocFailHook(request_size: usize, message: *const c_char);
    fn LongGCSync(capability: u32, time: i64);
    fn LongGCSyncEnd(time: i64);
}

const VERSION: &str = match option_env!("GHC_RTS_VERSION") {
    Some(value) => value,
    None => "unknown",
};
const RTS_WAY: &str = match option_env!("GHC_RTS_WAY") {
    Some(value) => value,
    None => "rts",
};

unsafe fn info_pair(key: *const c_char, value: *const c_char) {
    unsafe { printf(c" ,(\"%s\", \"%s\")\n".as_ptr(), key, value) };
}

unsafe fn info_pair_str(key: *const c_char, value: &str) {
    unsafe {
        printf(
            c" ,(\"%s\", \"%.*s\")\n".as_ptr(),
            key,
            value.len() as c_int,
            value.as_ptr(),
        )
    };
}

// Note [Native RTS info during bootstrap]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Hadrian supplies the compiler version and RTS way for this object.
// Report this host's default I/O manager until the Rust flag parser can
// select and report a runtime override.
#[unsafe(no_mangle)]
unsafe extern "C" fn printRtsInfo(config: RtsConfig) {
    unsafe {
        printf(c" [(\"GHC RTS\", \"YES\")\n".as_ptr());
        info_pair_str(c"GHC version".as_ptr(), VERSION);
        info_pair_str(c"RTS way".as_ptr(), RTS_WAY);
        info_pair(c"Host platform".as_ptr(), c"x86_64-unknown-linux".as_ptr());
        info_pair(c"Host architecture".as_ptr(), c"x86_64".as_ptr());
        info_pair(c"Host OS".as_ptr(), c"linux".as_ptr());
        info_pair(c"Host vendor".as_ptr(), c"unknown".as_ptr());
        info_pair(c"Word size".as_ptr(), c"64".as_ptr());
        info_pair(c"Compiler unregisterised".as_ptr(), c"NO".as_ptr());
        info_pair(c"Tables next to code".as_ptr(), c"YES".as_ptr());
        info_pair(
            c"Flag -with-rtsopts".as_ptr(),
            if config.rts_opts.is_null() {
                c"".as_ptr()
            } else {
                config.rts_opts
            },
        );
        if cfg!(ghc_rts_threaded) {
            info_pair(c"I/O manager default".as_ptr(), c"mio".as_ptr());
            info_pair(c"I/O managers".as_ptr(), c"mio".as_ptr());
        } else {
            info_pair(c"I/O manager default".as_ptr(), c"poll".as_ptr());
            info_pair(c"I/O managers".as_ptr(), c"select selectbis poll".as_ptr());
        }
        printf(c" ]\n".as_ptr());
    }
}

const EMPTY_CONFIG: RtsConfig = RtsConfig {
    rts_opts_enabled: 0,
    rts_opts_suggestions: 0,
    rts_opts: ptr::null(),
    rts_hs_main: 0,
    keep_cafs: 0,
    eventlog_writer: ptr::null(),
    defaults_hook: None,
    on_exit_hook: None,
    stack_overflow_hook: None,
    out_of_heap_hook: None,
    malloc_fail_hook: None,
    gc_done_hook: None,
    long_gc_sync: None,
    long_gc_sync_end: None,
};

// The first native Rust RTS does not enable the eventlog writer by default.
// Add its Rust writer table before qualifying eventlog support.
#[unsafe(no_mangle)]
static defaultRtsConfig: RtsConfig = RtsConfig {
    rts_opts_enabled: 3,
    rts_opts_suggestions: 1,
    rts_opts: ptr::null(),
    rts_hs_main: 0,
    keep_cafs: 0,
    eventlog_writer: ptr::null(),
    defaults_hook: Some(FlagDefaultsHook),
    on_exit_hook: Some(OnExitHook),
    stack_overflow_hook: Some(StackOverflowHook),
    out_of_heap_hook: Some(OutOfHeapHook),
    malloc_fail_hook: Some(MallocFailHook),
    gc_done_hook: None,
    long_gc_sync: Some(LongGCSync),
    long_gc_sync_end: Some(LongGCSyncEnd),
};

#[unsafe(no_mangle)]
static mut rtsConfig: RtsConfig = EMPTY_CONFIG;

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_opts_suggestions() -> c_int {
    unsafe { (rtsConfig.rts_opts_suggestions != 0) as c_int }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_opts_all() -> c_int {
    unsafe { (rtsConfig.rts_opts_enabled == 4) as c_int }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_report_malloc_failure(size: usize, message: *const c_char) {
    unsafe {
        let hook = rtsConfig.malloc_fail_hook.unwrap_or(MallocFailHook);
        hook(size, message);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_report_stack_overflow(stack_size: usize) {
    unsafe {
        let hook = rtsConfig.stack_overflow_hook.unwrap_or(StackOverflowHook);
        hook(stack_size);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_report_heap_overflow() {
    unsafe {
        // The native Rust flag parser has not supplied maxHeapSize yet.
        // Report an unknown heap limit until that value is available.
        let hook = rtsConfig.out_of_heap_hook.unwrap_or(OutOfHeapHook);
        hook(0, 0);
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_rts_opts_suggestions",
    ".hidden ghc_rust_rts_opts_all",
    ".hidden ghc_rust_report_malloc_failure",
    ".hidden ghc_rust_report_stack_overflow",
    ".hidden ghc_rust_report_heap_overflow",
);
