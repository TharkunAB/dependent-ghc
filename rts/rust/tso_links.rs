use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, Ordering};

core::arch::global_asm!(".hidden ghc_rust_set_tso_link");

/// Set a TSO queue link and record an old link when the TSO is clean.
///
/// # Safety
///
/// The caller must own `cap` and pass valid TSO fields, offsets, and callback.
/// The dirty field must be a four-byte word.
/// See Note [Rust TSO link write barrier] in rts/sm/Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_set_tso_link(
    cap: *mut c_void,
    tso: *mut u8,
    target: *mut c_void,
    dirty_offset: usize,
    link_offset: usize,
    barrier: unsafe extern "C" fn(*mut c_void, *mut c_void),
) {
    let dirty = unsafe { tso.add(dirty_offset).cast::<AtomicU32>() };
    if unsafe { (*dirty).load(Ordering::Relaxed) } == 0 {
        unsafe {
            (*dirty).store(1, Ordering::Relaxed);
            barrier(cap, tso.cast());
        }
    }
    unsafe { tso.add(link_offset).cast::<*mut c_void>().write(target) };
}
