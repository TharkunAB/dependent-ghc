#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("GC_EVAC_COMPLEX_LAYOUT_RS"));

unsafe extern "C" {
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_copy_fixed(
        gct: *mut u8,
        slot: *mut *mut u8,
        source: *mut u8,
        info: *mut u8,
        words: u32,
        generation: u32,
        tag: usize,
    );
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn words(header: usize, payload: usize) -> usize {
    header
        .checked_add(payload)
        .unwrap_or_else(|| unsafe { barf(c"native GC: closure size overflow".as_ptr()) })
}

#[inline]
unsafe fn info_words(info: *mut u8) -> usize {
    unsafe {
        words(
            words(
                HEADER_WORDS,
                info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize,
            ),
            info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize,
        )
    }
}

// Note [Native complex closure copy]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The collector stops mutators before this copy. A selector thunk can remain
// unevaluated: its scanner follows the selectee. A copied stack must relocate
// its sp field to the same offset in the new stack object.

/// Copy a closure whose size depends on its type or payload.
///
/// # Safety
///
/// The collector owns `gct`. `slot` points to a root for `closure`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_complex(
    gct: *mut u8,
    slot: *mut *mut u8,
    closure: *mut u8,
    descriptor: *mut u8,
    info: *mut u8,
    tag: usize,
    closure_type: u32,
) {
    unsafe {
        let kind = closure_type as usize;
        if kind == TYPE_WHITEHOLE {
            while AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire) == info.addr() {
                spin_loop();
            }
            ghc_rust_gc_evacuate_root(gct, slot);
            return;
        }
        let count = match kind {
            TYPE_MUT_VAR_CLEAN | TYPE_MUT_VAR_DIRTY => MUT_VAR_WORDS,
            TYPE_MVAR_CLEAN | TYPE_MVAR_DIRTY => MVAR_WORDS,
            TYPE_TVAR => TVAR_WORDS,
            TYPE_BLOCKING_QUEUE => BLOCKING_QUEUE_WORDS,
            TYPE_THUNK_SELECTOR => SELECTOR_WORDS,
            TYPE_WEAK | TYPE_PRIM | TYPE_MUT_PRIM => info_words(info),
            TYPE_BCO => {
                if HALFWORD_BYTES == 4 {
                    read::<u32>(closure, BCO_SIZE) as usize
                } else {
                    read::<u16>(closure, BCO_SIZE) as usize
                }
            }
            TYPE_PAP => words(PAP_WORDS, read::<u32>(closure, PAP_N_ARGS) as usize),
            TYPE_AP => words(AP_WORDS, read::<u32>(closure, AP_N_ARGS) as usize),
            TYPE_AP_STACK => words(AP_STACK_WORDS, read::<usize>(closure, AP_STACK_SIZE)),
            TYPE_ARR_WORDS => {
                let bytes = read::<usize>(closure, ARR_BYTES);
                words(ARR_WORDS, bytes.div_ceil(core::mem::size_of::<usize>()))
            }
            TYPE_MUT_ARR_PTRS_CLEAN
            | TYPE_MUT_ARR_PTRS_DIRTY
            | TYPE_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_MUT_ARR_PTRS_FROZEN_DIRTY => {
                words(MUT_ARR_WORDS, read::<usize>(closure, MUT_ARR_SIZE))
            }
            TYPE_SMALL_MUT_ARR_PTRS_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_DIRTY
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
            | TYPE_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY => words(
                SMALL_MUT_ARR_WORDS,
                read::<usize>(closure, SMALL_MUT_ARR_PTRS),
            ),
            TYPE_TSO => TSO_WORDS,
            TYPE_STACK => words(STACK_WORDS, read::<u32>(closure, STACK_SIZE) as usize),
            TYPE_TREC_CHUNK => TREC_WORDS,
            TYPE_CONTINUATION => words(
                CONTINUATION_WORDS,
                read::<usize>(closure, CONTINUATION_SIZE),
            ),
            _ => barf(c"native GC: invalid complex closure type".as_ptr()),
        };
        if count > u32::MAX as usize {
            barf(c"native GC: closure too large to copy".as_ptr());
        }
        let generation = read::<u16>(descriptor, BDESC_DEST_NO) as u32;
        let old_sp = if kind == TYPE_STACK {
            read::<*mut u8>(closure, STACK_SP)
        } else {
            ptr::null_mut()
        };
        ghc_rust_gc_copy_fixed(gct, slot, closure, info, count as u32, generation, tag);
        if kind == TYPE_STACK {
            let stack_begin = closure.addr() + STACK_PAYLOAD;
            let stack_end = closure.addr() + count * core::mem::size_of::<usize>();
            if old_sp.addr() < stack_begin || old_sp.addr() > stack_end {
                barf(c"native GC: invalid stack pointer".as_ptr());
            }
            let copied = AtomicPtr::from_ptr(slot).load(Ordering::Relaxed);
            let destination = copied.addr() & !tag;
            let relocated_sp = destination
                .checked_add(old_sp.addr() - closure.addr())
                .unwrap_or_else(|| barf(c"native GC: stack address overflow".as_ptr()));
            ptr::with_exposed_provenance_mut::<u8>(destination)
                .add(STACK_SP)
                .cast::<*mut u8>()
                .write(ptr::with_exposed_provenance_mut(relocated_sp));
        }
    }
}
