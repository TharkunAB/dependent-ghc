#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("GC_SCAVENGE_SRT_LAYOUT_RS"));

unsafe extern "C" {
    static major_gc: bool;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
}

// Note [Inline native SRT]
// ~~~~~~~~~~~~~~~~~~~~~~~~
// On x86-64 tables-next-to-code, every SRT offset is a signed 32-bit field
// in the standard info table. The function, thunk, and return table layouts
// use the same field.

/// Evacuate the SRT root referenced by an info table during a major GC.
///
/// # Safety
///
/// `info` points past a valid native info table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_srt(gct: *mut u8, info: *mut u8, _thunk: bool) {
    unsafe {
        if !AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed) {
            return;
        }
        let offset = info.sub(INFO_SRT_BACK).cast::<i32>().read() as isize;
        if offset != 0 {
            let mut srt = info.wrapping_offset(offset);
            ghc_rust_gc_evacuate_root(gct, &raw mut srt);
        }
    }
}

/// Evacuate the SRT root of a return info table during a major GC.
///
/// # Safety
///
/// `info` points past a valid native return info table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_ret_srt(gct: *mut u8, info: *mut u8) {
    unsafe { ghc_rust_gc_scavenge_srt(gct, info, false) }
}
