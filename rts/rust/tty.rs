use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, Ordering};

unsafe extern "C" {
    fn tcsetattr(fd: c_int, action: c_int, termios: *const c_void) -> c_int;
    fn sigemptyset(mask: *mut c_void) -> c_int;
    fn sigaddset(mask: *mut c_void, signal: c_int) -> c_int;
    fn sigprocmask(how: c_int, mask: *const c_void, old: *mut c_void) -> c_int;
}

#[repr(C)]
struct Sigset([u64; 16]);

const _: () = assert!(core::mem::size_of::<Sigset>() == 128);

static SAVED_TERMIOS: [AtomicPtr<c_void>; 3] = [const { AtomicPtr::new(null_mut()) }; 3];

core::arch::global_asm!(
    ".hidden ghc_rust_get_saved_termios",
    ".hidden ghc_rust_set_saved_termios",
    ".hidden ghc_rust_restore_termios",
    ".hidden ghc_rust_reset_terminal_settings",
);

/// Restore the saved terminal settings on standard descriptors.
///
/// Block SIGTTOU before calling this function.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_restore_termios(action: c_int) {
    for (fd, saved) in SAVED_TERMIOS.iter().enumerate() {
        let termios = saved.load(Ordering::Relaxed);
        if !termios.is_null() {
            unsafe { tcsetattr(fd as c_int, action, termios) };
        }
    }
}

/// Restore the terminal settings while SIGTTOU is blocked.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_reset_terminal_settings(
    action: c_int,
    signal: c_int,
    block: c_int,
    restore: c_int,
) {
    let mut mask = Sigset([0; 16]);
    let mut old = Sigset([0; 16]);
    unsafe {
        sigemptyset((&raw mut mask).cast());
        sigaddset((&raw mut mask).cast(), signal);
        sigprocmask(block, (&raw const mask).cast(), (&raw mut old).cast());
        ghc_rust_restore_termios(action);
        sigprocmask(restore, (&raw const old).cast(), null_mut());
    }
}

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

#[unsafe(no_mangle)]
unsafe extern "C" fn __hscore_get_saved_termios(fd: c_int) -> *mut c_void {
    unsafe { ghc_rust_get_saved_termios(fd) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn __hscore_set_saved_termios(fd: c_int, termios: *mut c_void) {
    unsafe { ghc_rust_set_saved_termios(fd, termios) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn resetTerminalSettings() {
    // Linux x86-64: TCSANOW=0, SIGTTOU=22, SIG_BLOCK=0, SIG_SETMASK=2.
    unsafe { ghc_rust_reset_terminal_settings(0, 22, 0, 2) };
}
