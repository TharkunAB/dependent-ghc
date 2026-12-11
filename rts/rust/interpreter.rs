use core::ffi::{c_int, c_void};

core::arch::global_asm!(".hidden ghc_rust_is_ret_bco_frame");

/// Check whether a frame pointer names a bytecode return frame.
///
/// # Safety
///
/// `frames` must point to `count` readable pointers. The caller must keep
/// the array stable during this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_is_ret_bco_frame(
    frame_head: usize,
    frames: *const *const c_void,
    count: usize,
) -> c_int {
    for index in 0..count {
        if unsafe { frames.add(index).read() }.addr() == frame_head {
            return 1;
        }
    }
    0
}
