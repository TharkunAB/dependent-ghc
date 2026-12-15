use core::ffi::{c_char, c_int, c_void};
use core::ptr;

use crate::rts_config::RtsConfig;

unsafe extern "C" {
    fn hs_init_ghc(argc: *mut c_int, argv: *mut *mut *mut c_char, config: RtsConfig);
    fn hs_exit_(wait_foreign_calls: bool);
    fn rts_lock() -> *mut c_void;
    fn rts_evalLazyIO(cap: *mut *mut c_void, main_closure: *mut c_void, result: *mut *mut c_void);
    fn rts_getSchedStatus(cap: *mut c_void) -> c_int;
    fn rts_unlock(cap: *mut c_void);
    fn stg_exit(status: c_int) -> !;
    fn errorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
}

// The configured native RTS does not enable INTERP_STATS. The C hooks are
// empty in this configuration.
#[unsafe(no_mangle)]
extern "C" fn interp_startup() {}

#[unsafe(no_mangle)]
extern "C" fn interp_shutdown() {}

core::arch::global_asm!(".hidden ghc_rust_main_exit_status");

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_main_exit_status(status: c_int) -> c_int {
    match status {
        1 => 0,
        2 => 250,
        3 => 252,
        4 => 251,
        _ => -1,
    }
}

// Note [Standalone Rust main path]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The generated C main passes Main.main and an RtsConfig by value.
// Initialize the RTS before interpreter setup, then run one bound main task.
// Read the scheduler result before releasing that task's capability.

/// Run a standalone Haskell main program and exit with its scheduler status.
///
/// # Safety
///
/// `argv` and `main_closure` must be valid for RTS initialization.
#[unsafe(no_mangle)]
unsafe extern "C" fn hs_main(
    mut argc: c_int,
    mut argv: *mut *mut c_char,
    main_closure: *mut c_void,
    config: RtsConfig,
) -> c_int {
    unsafe {
        hs_init_ghc(&raw mut argc, &raw mut argv, config);
        interp_startup();
        let mut cap = rts_lock();
        rts_evalLazyIO(&raw mut cap, main_closure, ptr::null_mut());
        let status = rts_getSchedStatus(cap);
        rts_unlock(cap);

        match status {
            2 => errorBelch(c"main thread exited (uncaught exception)".as_ptr()),
            3 => errorBelch(c"interrupted".as_ptr()),
            1 | 4 => {}
            _ => barf(c"main thread completed with invalid status".as_ptr()),
        }
        interp_shutdown();
        shutdownHaskellAndExit(ghc_rust_main_exit_status(status), 0)
    }
}

/// Shut down the RTS and terminate the process.
///
/// # Safety
///
/// The caller must not need the RTS after this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn shutdownHaskellAndExit(status: c_int, fast_exit: c_int) -> ! {
    unsafe {
        if fast_exit == 0 {
            hs_exit_(false);
        }
        stg_exit(status)
    }
}
