use core::ffi::{c_int, c_void};
use core::mem::size_of;
use core::sync::atomic::{AtomicI32, Ordering};

const _: () = assert!(size_of::<c_int>() == 4);

unsafe extern "C" {
    fn write(fd: c_int, data: *const c_void, length: usize) -> isize;
}

static TIMER_CONTROL_FD: AtomicI32 = AtomicI32::new(-1);

core::arch::global_asm!(".hidden ghc_rust_timer_control_fd_store");
core::arch::global_asm!(".hidden ghc_rust_timer_control_fd_load");
core::arch::global_asm!(".hidden ghc_rust_timer_control_fd_load_seq_cst");
core::arch::global_asm!(".hidden ghc_rust_timer_manager_notify");
core::arch::global_asm!(".hidden ghc_rust_timer_manager_die");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_timer_control_fd_store(fd: c_int) {
    TIMER_CONTROL_FD.store(fd, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_timer_control_fd_load() -> c_int {
    TIMER_CONTROL_FD.load(Ordering::Relaxed)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_timer_control_fd_load_seq_cst() -> c_int {
    TIMER_CONTROL_FD.load(Ordering::SeqCst)
}

/// Send a fixed signal packet when the timer manager has a control pipe.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_timer_manager_notify(packet: *const c_void) -> c_int {
    let fd = TIMER_CONTROL_FD.load(Ordering::Relaxed);
    if fd < 0 {
        return 0;
    }
    unsafe { write(fd, packet, 129) as c_int }
}

/// Send the timer manager's shutdown byte and clear its control descriptor.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_timer_manager_die(byte: u8) -> c_int {
    let fd = TIMER_CONTROL_FD.load(Ordering::Relaxed);
    if fd < 0 {
        return 0;
    }
    let result = unsafe { write(fd, (&raw const byte).cast(), 1) as c_int };
    TIMER_CONTROL_FD.store(-1, Ordering::Relaxed);
    result
}
