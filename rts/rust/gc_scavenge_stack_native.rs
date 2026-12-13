#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_STACK_LAYOUT_RS"));

unsafe extern "C" {
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_evacuate_blackhole(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_ret_srt(gct: *mut u8, info: *mut u8);
    fn ghc_rust_gc_scavenge_fun_args(
        gct: *mut u8,
        fun: *mut u8,
        args: *mut usize,
        count: usize,
    ) -> *mut usize;
}

#[inline]
fn advance(start: *mut usize, count: usize) -> *mut usize {
    let bytes = count
        .checked_mul(core::mem::size_of::<usize>())
        .unwrap_or_else(|| unsafe { barf(c"native GC: stack frame size overflow".as_ptr()) });
    let address = start
        .addr()
        .checked_add(bytes)
        .unwrap_or_else(|| unsafe { barf(c"native GC: stack frame address overflow".as_ptr()) });
    ptr::with_exposed_provenance_mut(address)
}

unsafe fn scan_small_bitmap(gct: *mut u8, start: *mut usize, size: usize, mut bits: usize) {
    unsafe {
        for index in 0..size {
            if bits & 1 == 0 {
                ghc_rust_gc_evacuate_root(gct, advance(start, index).cast());
            }
            bits >>= 1;
        }
    }
}

unsafe fn scan_large_bitmap(gct: *mut u8, start: *mut usize, bitmap: *mut usize, size: usize) {
    unsafe {
        if bitmap.read() < size {
            barf(c"native GC: invalid large bitmap".as_ptr());
        }
        let word_bits = usize::BITS as usize;
        for index in 0..size {
            let word = bitmap.add(1 + index / word_bits).read();
            if (word >> (index % word_bits)) & 1 == 0 {
                ghc_rust_gc_evacuate_root(gct, advance(start, index).cast());
            }
        }
    }
}

// Note [Native stack frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~
// An update frame must retain its blackhole. Following an indirection would
// let the later update overwrite the result closure. Other frames use their
// return info table bitmap to identify pointer slots.

/// Scan one copied stack section and update its closure roots.
///
/// # Safety
///
/// `[start, end)` is a valid stack section owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_stack(
    gct: *mut u8,
    start: *mut usize,
    end: *mut usize,
) {
    unsafe {
        let mut current = start;
        while current < end {
            let info = ptr::with_exposed_provenance_mut::<u8>(
                AtomicUsize::from_ptr(current).load(Ordering::Acquire),
            );
            let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
            let next = match kind {
                TYPE_UPDATE_FRAME => {
                    ghc_rust_gc_evacuate_blackhole(
                        gct,
                        current.cast::<u8>().add(UPDATE_UPDATEE).cast(),
                    );
                    advance(current, UPDATE_WORDS)
                }
                TYPE_CATCH_STM_FRAME
                | TYPE_CATCH_RETRY_FRAME
                | TYPE_ATOMICALLY_FRAME
                | TYPE_UNDERFLOW_FRAME
                | TYPE_STOP_FRAME
                | TYPE_CATCH_FRAME
                | TYPE_RET_SMALL
                | TYPE_ANN_FRAME => {
                    let bitmap = info.sub(INFO_LAYOUT_BACK).cast::<usize>().read();
                    let size = bitmap & BITMAP_SIZE_MASK_VALUE;
                    let bits = bitmap >> BITMAP_BITS_SHIFT_VALUE;
                    let payload = advance(current, 1);
                    scan_small_bitmap(gct, payload, size, bits);
                    ghc_rust_gc_scavenge_ret_srt(gct, info);
                    advance(payload, size)
                }
                TYPE_RET_BCO => {
                    let slot = advance(current, 1).cast::<*mut u8>();
                    ghc_rust_gc_evacuate_root(gct, slot);
                    let bco = (*slot).cast::<u8>();
                    let bitmap = bco.add(BCO_BITMAP).cast::<usize>();
                    let size = bitmap.read();
                    let payload = advance(current, 2);
                    scan_large_bitmap(gct, payload, bitmap, size);
                    advance(payload, size)
                }
                TYPE_RET_BIG => {
                    let offset = info.sub(INFO_LAYOUT_BACK).cast::<i32>().read() as isize;
                    let bitmap = info.wrapping_offset(offset).cast::<usize>();
                    let size = bitmap.read();
                    let payload = advance(current, 1);
                    scan_large_bitmap(gct, payload, bitmap, size);
                    ghc_rust_gc_scavenge_ret_srt(gct, info);
                    advance(payload, size)
                }
                TYPE_RET_FUN => {
                    let slot = current.cast::<u8>().add(RET_FUN_FUN).cast::<*mut u8>();
                    ghc_rust_gc_evacuate_root(gct, slot);
                    let payload = current.cast::<u8>().add(RET_FUN_PAYLOAD).cast::<usize>();
                    let next = ghc_rust_gc_scavenge_fun_args(
                        gct,
                        *slot,
                        payload,
                        current
                            .cast::<u8>()
                            .add(RET_FUN_SIZE)
                            .cast::<usize>()
                            .read(),
                    );
                    ghc_rust_gc_scavenge_ret_srt(gct, info);
                    next
                }
                _ => barf(c"native GC: invalid stack frame type".as_ptr()),
            };
            if next <= current || next > end {
                barf(c"native GC: stack frame exceeds section".as_ptr());
            }
            current = next;
        }
    }
}
