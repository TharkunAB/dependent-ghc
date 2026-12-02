use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};

static SAVED_TERMIOS: [AtomicPtr<c_void>; 3] = [const { AtomicPtr::new(null_mut()) }; 3];

core::arch::global_asm!(
    ".hidden ghc_rust_get_saved_termios",
    ".hidden ghc_rust_set_saved_termios",
);

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_saved_termios(fd: c_int) -> *mut c_void {
    match usize::try_from(fd)
        .ok()
        .and_then(|index| SAVED_TERMIOS.get(index))
    {
        Some(slot) => slot.load(Ordering::Relaxed),
        None => null_mut(),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_set_saved_termios(fd: c_int, ts: *mut c_void) {
    if let Some(slot) = usize::try_from(fd)
        .ok()
        .and_then(|index| SAVED_TERMIOS.get(index))
    {
        slot.store(ts, Ordering::Relaxed);
    }
}
