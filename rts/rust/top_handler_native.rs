#![no_std]

use core::ffi::{c_char, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("TOP_HANDLER_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_top_handler_init();
    fn ghc_rust_top_handler_set(weak: *mut c_void);
    fn ghc_rust_top_handler_weak() -> *mut c_void;
    fn ghc_rust_top_handler_thread(
        weak: *mut c_void,
        key_offset: usize,
        check_key: Option<unsafe extern "C" fn(*mut c_void)>,
        invalid_weak: unsafe extern "C" fn(*mut c_void, *mut u8),
    ) -> *mut c_void;
    fn ghc_rust_top_handler_exit();
    fn barf(format: *const c_char, ...) -> !;
}

static TOP_HANDLER_LOCK: AtomicBool = AtomicBool::new(false);

struct TopHandlerLock;

impl TopHandlerLock {
    fn acquire() -> Self {
        while TOP_HANDLER_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for TopHandlerLock {
    fn drop(&mut self) {
        TOP_HANDLER_LOCK.store(false, Ordering::Release);
    }
}

// Note [Top handler ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The stable pointer keeps the Weak# live. The lock protects replacement and
// dereference of that pointer. A dead Weak# has no top handler thread.

unsafe extern "C" fn invalid_weak(weak: *mut c_void, info: *mut u8) {
    unsafe {
        barf(
            c"getTopHandlerThread: neither a WEAK nor a DEAD_WEAK: %p %p".as_ptr(),
            weak,
            info,
        )
    }
}

/// Reset the top handler pointer during RTS initialization.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initTopHandler() {
    let _guard = TopHandlerLock::acquire();
    unsafe { ghc_rust_top_handler_init() };
}

/// Keep the current main thread's Weak# reachable through a stable pointer.
///
/// # Safety
///
/// `weak` must point to a live Weak# closure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_setMainThread(weak: *mut c_void) {
    let _guard = TopHandlerLock::acquire();
    unsafe { ghc_rust_top_handler_set(weak) };
}

/// Return the main thread if its Weak# is still live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getTopHandlerThread() -> *mut c_void {
    let _guard = TopHandlerLock::acquire();
    let weak = unsafe { ghc_rust_top_handler_weak() };
    if weak.is_null() {
        return null_mut();
    }
    unsafe { ghc_rust_top_handler_thread(weak, WEAK_KEY, None, invalid_weak) }
}

/// Release the top handler's stable pointer during RTS shutdown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitTopHandler() {
    let _guard = TopHandlerLock::acquire();
    unsafe { ghc_rust_top_handler_exit() };
}
