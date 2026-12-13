#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_COMPLEX_LAYOUT_RS"));

unsafe extern "C" {
    static stg_MVAR_CLEAN_info: u8;
    static stg_MVAR_DIRTY_info: u8;
    static stg_TVAR_CLEAN_info: u8;
    static stg_TVAR_DIRTY_info: u8;
    static stg_MUT_VAR_CLEAN_info: u8;
    static stg_MUT_VAR_DIRTY_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    static stg_MUT_ARR_PTRS_CLEAN_info: u8;
    static stg_MUT_ARR_PTRS_DIRTY_info: u8;
    static stg_MUT_ARR_PTRS_FROZEN_CLEAN_info: u8;
    static stg_MUT_ARR_PTRS_FROZEN_DIRTY_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_CLEAN_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_DIRTY_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY_info: u8;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_stack(gct: *mut u8, start: *mut usize, end: *mut usize);
    fn ghc_rust_gc_scavenge_pap(gct: *mut u8, closure: *mut usize, kind: u32) -> *mut usize;
    fn ghc_rust_gc_scavenge_tso(gct: *mut u8, closure: *mut usize);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn advance(start: *mut usize, count: usize) -> *mut usize {
    let bytes = count
        .checked_mul(core::mem::size_of::<usize>())
        .unwrap_or_else(|| unsafe { barf(c"native GC: scanner size overflow".as_ptr()) });
    let address = start
        .addr()
        .checked_add(bytes)
        .unwrap_or_else(|| unsafe { barf(c"native GC: scanner address overflow".as_ptr()) });
    ptr::with_exposed_provenance_mut(address)
}

#[inline]
fn words(header: usize, payload: usize) -> usize {
    header
        .checked_add(payload)
        .unwrap_or_else(|| unsafe { barf(c"native GC: scanner word count overflow".as_ptr()) })
}

#[inline]
unsafe fn root(gct: *mut u8, closure: *mut usize, offset: usize) {
    unsafe { ghc_rust_gc_evacuate_root(gct, closure.cast::<u8>().add(offset).cast()) }
}

#[inline]
unsafe fn set_info(closure: *mut usize, clean: *const u8, dirty: *const u8, failed: bool) {
    let info = if failed { dirty } else { clean };
    unsafe { AtomicUsize::from_ptr(closure).store(info.addr(), Ordering::Release) }
}

unsafe fn scan_mut_array(gct: *mut u8, closure: *mut usize, frozen: bool) -> *mut usize {
    unsafe {
        let bytes = closure.cast::<u8>();
        let count = read::<usize>(bytes, MUT_ARR_PTRS);
        let size = read::<usize>(bytes, MUT_ARR_SIZE);
        let card_words = size
            .checked_sub(count)
            .unwrap_or_else(|| barf(c"native GC: invalid mutable array size".as_ptr()));
        let card_count = count
            .checked_add((1 << MUT_ARR_CARD_BITS) - 1)
            .unwrap_or_else(|| barf(c"native GC: invalid mutable array length".as_ptr()))
            >> MUT_ARR_CARD_BITS;
        if card_count
            > card_words
                .checked_mul(core::mem::size_of::<usize>())
                .unwrap_or_else(|| barf(c"native GC: invalid mutable array cards".as_ptr()))
        {
            barf(c"native GC: invalid mutable array cards".as_ptr());
        }
        let payload = bytes.add(MUT_ARR_PAYLOAD).cast::<usize>();
        let cards = advance(payload, count).cast::<u8>();
        let mut any_failed = false;
        for card in 0..card_count {
            let first = card << MUT_ARR_CARD_BITS;
            let last = core::cmp::min(first.saturating_add(1 << MUT_ARR_CARD_BITS), count);
            for index in first..last {
                ghc_rust_gc_evacuate_root(gct, advance(payload, index).cast());
            }
            let failed = read::<bool>(gct, GCT_FAILED_TO_EVAC);
            cards.add(card).write(failed as u8);
            any_failed |= failed;
            write(gct, GCT_FAILED_TO_EVAC, false);
        }
        write(gct, GCT_FAILED_TO_EVAC, any_failed);
        let clean = if frozen {
            ptr::addr_of!(stg_MUT_ARR_PTRS_FROZEN_CLEAN_info)
        } else {
            ptr::addr_of!(stg_MUT_ARR_PTRS_CLEAN_info)
        };
        let dirty = if frozen {
            ptr::addr_of!(stg_MUT_ARR_PTRS_FROZEN_DIRTY_info)
        } else {
            ptr::addr_of!(stg_MUT_ARR_PTRS_DIRTY_info)
        };
        set_info(closure, clean, dirty, any_failed);
        advance(closure, words(MUT_ARR_WORDS, size))
    }
}

unsafe fn scan_small_mut_array(gct: *mut u8, closure: *mut usize, frozen: bool) -> *mut usize {
    unsafe {
        let bytes = closure.cast::<u8>();
        let count = read::<usize>(bytes, SMALL_MUT_ARR_PTRS);
        let payload = bytes.add(SMALL_MUT_ARR_PAYLOAD).cast::<usize>();
        for index in 0..count {
            ghc_rust_gc_evacuate_root(gct, advance(payload, index).cast());
        }
        let failed = read::<bool>(gct, GCT_FAILED_TO_EVAC);
        let clean = if frozen {
            ptr::addr_of!(stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info)
        } else {
            ptr::addr_of!(stg_SMALL_MUT_ARR_PTRS_CLEAN_info)
        };
        let dirty = if frozen {
            ptr::addr_of!(stg_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY_info)
        } else {
            ptr::addr_of!(stg_SMALL_MUT_ARR_PTRS_DIRTY_info)
        };
        set_info(closure, clean, dirty, failed);
        advance(closure, words(SMALL_MUT_ARR_WORDS, count))
    }
}

// Note [Native mutable scanning]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Mutable records disable eager promotion while their fields are scanned.
// Mutable arrays keep card state and enter the mutable list after scanning.
// Stack frames and PAP arguments need their own bitmap scanner.

/// Scan a copied closure that requires type-specific traversal.
///
/// # Safety
///
/// `closure` is a valid copied closure in `block` owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_complex(
    gct: *mut u8,
    _block: *mut u8,
    closure: *mut usize,
    info: *mut u8,
    closure_type: u32,
) -> *mut usize {
    unsafe {
        let kind = closure_type as usize;
        let bytes = closure.cast::<u8>();
        let saved_eager = read::<bool>(gct, GCT_EAGER_PROMOTION);
        let next = match kind {
            TYPE_MVAR_CLEAN | TYPE_MVAR_DIRTY => {
                write(gct, GCT_EAGER_PROMOTION, false);
                for offset in [MVAR_HEAD, MVAR_TAIL, MVAR_VALUE] {
                    root(gct, closure, offset);
                }
                set_info(
                    closure,
                    ptr::addr_of!(stg_MVAR_CLEAN_info),
                    ptr::addr_of!(stg_MVAR_DIRTY_info),
                    read(gct, GCT_FAILED_TO_EVAC),
                );
                advance(closure, MVAR_WORDS)
            }
            TYPE_TVAR => {
                write(gct, GCT_EAGER_PROMOTION, false);
                root(gct, closure, TVAR_VALUE);
                root(gct, closure, TVAR_QUEUE);
                set_info(
                    closure,
                    ptr::addr_of!(stg_TVAR_CLEAN_info),
                    ptr::addr_of!(stg_TVAR_DIRTY_info),
                    read(gct, GCT_FAILED_TO_EVAC),
                );
                advance(closure, TVAR_WORDS)
            }
            TYPE_BCO => {
                for offset in [BCO_INSTRS, BCO_LITERALS, BCO_PTRS] {
                    root(gct, closure, offset);
                }
                let size = if HALFWORD_BYTES == 4 {
                    read::<u32>(bytes, BCO_SIZE) as usize
                } else {
                    read::<u16>(bytes, BCO_SIZE) as usize
                };
                advance(closure, size)
            }
            TYPE_MUT_VAR_CLEAN | TYPE_MUT_VAR_DIRTY => {
                write(gct, GCT_EAGER_PROMOTION, false);
                root(gct, closure, MUT_VAR_VAR);
                set_info(
                    closure,
                    ptr::addr_of!(stg_MUT_VAR_CLEAN_info),
                    ptr::addr_of!(stg_MUT_VAR_DIRTY_info),
                    read(gct, GCT_FAILED_TO_EVAC),
                );
                advance(closure, MUT_VAR_WORDS)
            }
            TYPE_BLOCKING_QUEUE => {
                write(gct, GCT_EAGER_PROMOTION, false);
                for offset in [
                    BLOCKING_QUEUE_BH,
                    BLOCKING_QUEUE_OWNER,
                    BLOCKING_QUEUE_QUEUE,
                    BLOCKING_QUEUE_LINK,
                ] {
                    root(gct, closure, offset);
                }
                set_info(
                    closure,
                    ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info),
                    ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info),
                    read(gct, GCT_FAILED_TO_EVAC),
                );
                advance(closure, BLOCKING_QUEUE_WORDS)
            }
            TYPE_THUNK_SELECTOR => {
                root(gct, closure, SELECTOR_SELECTEE);
                advance(closure, SELECTOR_WORDS)
            }
            TYPE_AP_STACK => {
                root(gct, closure, AP_STACK_FUN);
                let payload = bytes.add(AP_STACK_PAYLOAD).cast::<usize>();
                let end = advance(payload, read::<usize>(bytes, AP_STACK_SIZE));
                ghc_rust_gc_scavenge_stack(gct, payload, end);
                end
            }
            TYPE_PAP | TYPE_AP => ghc_rust_gc_scavenge_pap(gct, closure, closure_type),
            TYPE_ARR_WORDS => {
                let length = read::<usize>(bytes, ARR_BYTES);
                advance(
                    closure,
                    words(ARR_WORDS, length.div_ceil(core::mem::size_of::<usize>())),
                )
            }
            TYPE_MUT_ARR_PTRS_CLEAN
            | TYPE_MUT_ARR_PTRS_DIRTY
            | TYPE_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_MUT_ARR_PTRS_FROZEN_DIRTY => {
                let frozen = kind == TYPE_MUT_ARR_PTRS_FROZEN_CLEAN
                    || kind == TYPE_MUT_ARR_PTRS_FROZEN_DIRTY;
                if !frozen {
                    write(gct, GCT_EAGER_PROMOTION, false);
                }
                let next = scan_mut_array(gct, closure, frozen);
                if !frozen {
                    write(gct, GCT_FAILED_TO_EVAC, true);
                }
                next
            }
            TYPE_SMALL_MUT_ARR_PTRS_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_DIRTY
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY => {
                let frozen = kind == TYPE_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
                    || kind == TYPE_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY;
                if !frozen {
                    write(gct, GCT_EAGER_PROMOTION, false);
                }
                let next = scan_small_mut_array(gct, closure, frozen);
                if !frozen {
                    write(gct, GCT_FAILED_TO_EVAC, true);
                }
                next
            }
            TYPE_TSO => {
                ghc_rust_gc_scavenge_tso(gct, closure);
                advance(closure, TSO_WORDS)
            }
            TYPE_STACK => {
                write(gct, GCT_EAGER_PROMOTION, false);
                let payload = bytes.add(STACK_PAYLOAD).cast::<usize>();
                let end = advance(payload, read::<u32>(bytes, STACK_SIZE) as usize);
                let sp = read::<*mut usize>(bytes, STACK_SP);
                if sp < payload || sp > end {
                    barf(c"native GC: invalid stack scan range".as_ptr());
                }
                ghc_rust_gc_scavenge_stack(gct, sp, end);
                write(
                    bytes,
                    STACK_DIRTY,
                    read::<bool>(gct, GCT_FAILED_TO_EVAC) as u8,
                );
                end
            }
            TYPE_MUT_PRIM => {
                write(gct, GCT_EAGER_PROMOTION, false);
                let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
                let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
                for index in 0..pointers {
                    ghc_rust_gc_evacuate_root(
                        gct,
                        advance(closure, words(HEADER_WORDS, index)).cast(),
                    );
                }
                write(gct, GCT_FAILED_TO_EVAC, true);
                advance(closure, words(words(HEADER_WORDS, pointers), nonpointers))
            }
            TYPE_TREC_CHUNK => {
                write(gct, GCT_EAGER_PROMOTION, false);
                root(gct, closure, TREC_PREV);
                let count = read::<usize>(bytes, TREC_NEXT_IDX);
                if count > TREC_MAX {
                    barf(c"native GC: invalid transaction record length".as_ptr());
                }
                for index in 0..count {
                    let entry = bytes.add(TREC_ENTRIES + index * TREC_ENTRY_BYTES);
                    for offset in [TREC_TVAR, TREC_EXPECTED, TREC_NEW] {
                        ghc_rust_gc_evacuate_root(gct, entry.add(offset).cast());
                    }
                }
                write(gct, GCT_FAILED_TO_EVAC, true);
                advance(closure, TREC_WORDS)
            }
            TYPE_CONTINUATION => {
                let payload = bytes.add(CONTINUATION_PAYLOAD).cast::<usize>();
                let end = advance(payload, read::<usize>(bytes, CONTINUATION_SIZE));
                ghc_rust_gc_scavenge_stack(gct, payload, end);
                end
            }
            _ => barf(c"native GC: invalid complex scan closure".as_ptr()),
        };
        write(gct, GCT_EAGER_PROMOTION, saved_eager);
        next
    }
}
