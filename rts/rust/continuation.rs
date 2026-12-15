use core::ffi::c_void;
use core::ptr;

core::arch::global_asm!(".hidden ghc_rust_continuation_mask_frame");

/// Select the return frame for the current exception mask state.
/// A null result means that `info` is not an exception mask frame.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_continuation_mask_frame(
    info: *const c_void,
    blocked: bool,
    interruptible: bool,
    unmasked: *const c_void,
    masked: *const c_void,
    uninterruptible: *const c_void,
) -> *const c_void {
    if info != unmasked && info != masked && info != uninterruptible {
        return ptr::null();
    }
    if !blocked {
        unmasked
    } else if !interruptible {
        uninterruptible
    } else {
        masked
    }
}
