#![no_std]

use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("MARK_SLOP_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    fn closure_sizeW_(closure: *const u8, info: *const u8) -> u32;
    fn ghc_rust_write_slop_marker(slop: *mut usize, words: usize);
    #[cfg(ghc_rts_profiling)]
    static era: u32;
    #[cfg(ghc_rts_profiling)]
    fn LDV_recordDead(closure: *const u8, words: u32);
}

#[inline]
unsafe fn info_table(closure: *const u8) -> *const u8 {
    unsafe {
        AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast_mut().cast::<*mut u8>())
            .load(Ordering::Relaxed)
            .wrapping_sub(INFO_BIAS)
    }
}

#[cfg(ghc_rts_profiling)]
#[inline]
unsafe fn inherently_used(info: *const u8) -> bool {
    let kind = unsafe { info.add(INFO_TYPE).cast::<u32>().read() };
    matches!(
        kind,
        TAG_TSO
            | TAG_STACK
            | TAG_MVAR_CLEAN
            | TAG_MVAR_DIRTY
            | TAG_TVAR
            | TAG_MUT_ARR_PTRS_CLEAN
            | TAG_MUT_ARR_PTRS_DIRTY
            | TAG_MUT_ARR_PTRS_FROZEN_CLEAN
            | TAG_MUT_ARR_PTRS_FROZEN_DIRTY
            | TAG_SMALL_MUT_ARR_PTRS_CLEAN
            | TAG_SMALL_MUT_ARR_PTRS_DIRTY
            | TAG_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
            | TAG_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY
            | TAG_ARR_WORDS
            | TAG_WEAK
            | TAG_MUT_VAR_CLEAN
            | TAG_MUT_VAR_DIRTY
            | TAG_BCO
            | TAG_PRIM
            | TAG_MUT_PRIM
            | TAG_TREC_CHUNK
    )
}

#[inline]
unsafe fn mark_immutable_slop(closure: *mut u8, words: u32) {
    unsafe {
        let flags = &raw const RtsFlags;
        let sanity = flags.add(FLAGS_SANITY).cast::<bool>().read();
        #[cfg(ghc_rts_profiling)]
        let want_to_mark = sanity || era > 0;
        #[cfg(not(ghc_rts_profiling))]
        let want_to_mark = sanity;
        if !want_to_mark
            || AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
                != 1
            || flags.add(FLAGS_NONMOVING).cast::<bool>().read()
        {
            return;
        }

        ghc_rust_write_slop_marker(
            closure.cast::<usize>().add(THUNK_HEADER_WORDS),
            words.wrapping_sub(THUNK_HEADER_WORDS as u32) as usize,
        );
    }
}

/// Record an overwritten closure and mark its unused words when safe.
///
/// # Safety
///
/// `closure` must point to a complete heap closure that the caller owns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stg_overwritingClosure(closure: *mut u8) {
    unsafe {
        let info = info_table(closure);
        let words = closure_sizeW_(closure, info);
        #[cfg(ghc_rts_profiling)]
        if era > 0 && !inherently_used(info) {
            LDV_recordDead(closure, words);
        }
        mark_immutable_slop(closure, words);
    }
}

/// Record an overwritten AP_STACK and mark its unused words when safe.
///
/// # Safety
///
/// `closure` must point to a complete AP_STACK that the caller owns.
/// `words` must be its size in words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stg_overwritingClosureSize(closure: *mut u8, words: u32) {
    unsafe {
        #[cfg(ghc_rts_profiling)]
        if era > 0 {
            LDV_recordDead(closure, words);
        }
        mark_immutable_slop(closure, words);
    }
}
