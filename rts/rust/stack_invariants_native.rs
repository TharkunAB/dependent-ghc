#![no_std]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("STACK_INVARIANTS_LAYOUT_RS"));

unsafe extern "C" {
    static stg_ctoi_t_info: u8;
    fn barf(format: *const c_char, ...) -> !;
}

const WORD_BYTES: usize = core::mem::size_of::<usize>();

#[inline]
unsafe fn frame_words(frame: *mut usize, info: *mut u8) -> usize {
    unsafe {
        let kind = info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize;
        match kind {
            TYPE_RET_FUN => {
                RET_FUN_WORDS + frame.cast::<u8>().add(RET_FUN_SIZE).cast::<usize>().read()
            }
            TYPE_RET_BIG => {
                let offset = info.sub(INFO_LAYOUT_BACK).cast::<i32>().read() as isize;
                1 + info.wrapping_offset(offset).cast::<usize>().read()
            }
            TYPE_RET_BCO => {
                let bco = ptr::with_exposed_provenance::<u8>(frame.add(1).read());
                2 + bco.add(BCO_BITMAP).cast::<usize>().read()
            }
            _ => {
                let bitmap = info.sub(INFO_LAYOUT_BACK).cast::<usize>().read();
                1 + (bitmap & BITMAP_SIZE_MASK_VALUE)
            }
        }
    }
}

// Note [Tuple spill restoration]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// An AP_STACK can restore nested interpreter tuple frames. The last restored
// frame receives the previous TSO spill count. The first frame supplies the
// new count for the resumed stack.
/// Restore tuple-spill state after an AP_STACK copies stack words.
///
/// # Safety
///
/// `[sp, sp + words)` must contain complete return frames owned by `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn restoreStackInvariants(tso: *mut u8, sp: *mut usize, words: usize) {
    unsafe {
        let end = sp.wrapping_add(words);
        let mut frame = sp;
        let mut first: *mut usize = ptr::null_mut();
        let mut last: *mut usize = ptr::null_mut();
        while frame < end {
            let info = AtomicPtr::from_ptr(frame.cast::<*mut u8>()).load(Ordering::Acquire);
            if info == (&raw const stg_ctoi_t_info).cast_mut() {
                if first.is_null() {
                    first = frame;
                }
                last = frame;
            }
            let size = frame_words(frame, info);
            if size == 0 || size > (end.addr() - frame.addr()) / WORD_BYTES {
                barf(c"native stack restoration: invalid return frame".as_ptr());
            }
            frame = frame.add(size);
        }
        if !last.is_null() {
            let old = tso.add(TSO_TUPLE_SPILL).cast::<usize>().read();
            last.add(CTOI_SPILL_WORD).write(old);
            let next = first.add(CTOI_TUPLE_INFO_WORD).read() >> 24;
            tso.add(TSO_TUPLE_SPILL).cast::<usize>().write(next);
        }
    }
}
