use core::ffi::c_uint;
use core::sync::atomic::{AtomicBool, Ordering};

static PAUSE_REQUEST: AtomicBool = AtomicBool::new(false);
static EXIT_REQUEST: AtomicBool = AtomicBool::new(false);

core::arch::global_asm!(
    ".hidden ghc_rust_ticker_init_requests",
    ".hidden ghc_rust_ticker_load_requests",
    ".hidden ghc_rust_ticker_set_paused",
    ".hidden ghc_rust_ticker_exit_requested",
    ".hidden ghc_rust_ticker_request_exit",
);

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_ticker_init_requests() {
    PAUSE_REQUEST.store(true, Ordering::Relaxed);
    EXIT_REQUEST.store(false, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_ticker_load_requests() -> c_uint {
    let paused = PAUSE_REQUEST.load(Ordering::Acquire);
    let exit = EXIT_REQUEST.load(Ordering::Relaxed);
    c_uint::from(paused) | (c_uint::from(exit) << 1)
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_ticker_set_paused(paused: bool) {
    PAUSE_REQUEST.store(paused, Ordering::Release);
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_ticker_exit_requested() -> bool {
    EXIT_REQUEST.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_ticker_request_exit() {
    EXIT_REQUEST.store(true, Ordering::Release);
}
