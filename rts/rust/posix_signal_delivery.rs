use core::ffi::{c_char, c_int, c_void};
use core::ptr;

core::arch::global_asm!(
    ".hidden ghc_rust_signal_packet",
    ".hidden ghc_rust_pending_signal",
    ".hidden ghc_rust_free_signal_handlers",
    ".hidden ghc_rust_record_signal_handler",
);

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn sigaddset(set: *mut c_void, sig: c_int) -> c_int;
    fn sigdelset(set: *mut c_void, sig: c_int) -> c_int;
}

// MIO.c and Signals.c check the size of the native opaque record.
const SIGINFO_SIZE: usize = 128;

/// Write the signal tag and payload for readControlMessage.
///
/// # Safety
///
/// This runs in the signal handler. Use only a fixed-size copy or zero fill.
/// `packet` points to 129 writable bytes and does not overlap `info`.
/// A non-null `info` points to one native siginfo_t.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_signal_packet(packet: *mut u8, sig: c_int, info: *const u8) {
    unsafe {
        packet.write(sig as u8);
        if info.is_null() {
            ptr::write_bytes(packet.add(1), 0, SIGINFO_SIZE);
        } else {
            ptr::copy_nonoverlapping(info, packet.add(1), SIGINFO_SIZE);
        }
    }
}

/// Copy a pending signal unless the program restored the default action.
///
/// # Safety
///
/// The scheduler blocks user signals before it reads the pending stack.
/// `info` points to one pending siginfo_t. runHandlersPtr owns the result.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_pending_signal(
    info: *const u8,
    action: isize,
    default_action: isize,
) -> *mut u8 {
    if action == default_action {
        return ptr::null_mut();
    }
    unsafe {
        let copy =
            stgMallocBytes(SIGINFO_SIZE, c"startPendingSignalHandlers".as_ptr()).cast::<u8>();
        ptr::copy_nonoverlapping(info, copy, SIGINFO_SIZE);
        copy
    }
}

/// Record the action after sigaction succeeds and update the signal mask.
///
/// # Safety
///
/// The caller blocks this signal and owns its slot and the user signal mask.
/// Signals.c checks the STG_SIG_RST and STG_SIG_HAN values.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_record_signal_handler(
    slot: *mut isize,
    mask: *mut c_void,
    signal: c_int,
    action: c_int,
) {
    unsafe {
        slot.write(action as isize);
        if matches!(action, -5 | -4) {
            sigaddset(mask, signal);
        } else {
            sigdelset(mask, signal);
        }
    }
}

/// Release the handler array when the RTS stops.
///
/// # Safety
///
/// The caller owns both fields and the allocation they describe.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_free_signal_handlers(table: *mut *mut isize, count: *mut isize) {
    unsafe {
        let handlers = table.read();
        if !handlers.is_null() {
            stgFree(handlers.cast());
            table.write(ptr::null_mut());
            count.write(0);
        }
    }
}
