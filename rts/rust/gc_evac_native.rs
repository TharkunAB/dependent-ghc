#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};

include!(env!("GC_EVAC_LAYOUT_RS"));

unsafe extern "C" {
    static mblock_address_space: u8;
    static RtsFlags: u8;
    static major_gc: bool;
    static deadlock_detect_gc: bool;
    fn barf(format: *const c_char, ...) -> !;
    fn todo_block_full(size_words: u32, workspace: *mut u8) -> *mut usize;
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_alloc_nonmoving_copy(
        gct: *mut u8,
        size_words: u32,
        generation: u32,
    ) -> *mut usize;
    fn ghc_rust_gc_evacuate_special(
        gct: *mut u8,
        slot: *mut *mut u8,
        closure: *mut u8,
        descriptor: *mut u8,
        info: *mut u8,
        tag: usize,
        closure_type: u32,
    ) -> bool;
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
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
fn descriptor_for(closure: *mut u8) -> *mut u8 {
    let address = closure.addr();
    let descriptor = ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT)
        | (address & !MBLOCK_MASK_VALUE);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn heap_allocated(closure: *mut u8) -> bool {
    unsafe {
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_BEGIN);
        let end = read::<usize>(range, HEAP_END);
        closure.addr() >= begin && closure.addr() < end
    }
}

#[inline]
unsafe fn info_type(info: *mut u8) -> u32 {
    unsafe { info.sub(INFO_TYPE_BACK).cast::<u32>().read() }
}

#[inline]
unsafe fn closure_size(info: *mut u8, thunk: bool) -> usize {
    unsafe {
        let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
        let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
        let header = if thunk {
            THUNK_HEADER_WORDS
        } else {
            HEADER_WORDS
        };
        header.wrapping_add(pointers).wrapping_add(nonpointers)
    }
}

// Note [Deadlock copy allocation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A deadlock-detection collection puts every copy in nonmoving storage.
// Check this path before promotion. It must not set failed_to_evac.
unsafe fn allocate_copy(gct: *mut u8, words: usize, mut generation: u32) -> *mut usize {
    unsafe {
        if words > u32::MAX as usize {
            barf(c"native GC: closure too large to copy".as_ptr());
        }
        #[cfg(ghc_rts_threaded)]
        let nonmoving = flag::<bool>(FLAGS_NONMOVING);
        #[cfg(ghc_rts_threaded)]
        if nonmoving
            && AtomicBool::from_ptr(ptr::addr_of!(deadlock_detect_gc).cast_mut())
                .load(Ordering::Relaxed)
        {
            return ghc_rust_gc_alloc_nonmoving_copy(gct, words as u32, generation);
        }
        let target = read::<u32>(gct, GCT_EVAC_GEN);
        if generation < target {
            if read::<bool>(gct, GCT_EAGER_PROMOTION) {
                generation = target;
            } else {
                write(gct, GCT_FAILED_TO_EVAC, true);
            }
        }
        #[cfg(ghc_rts_threaded)]
        if nonmoving {
            return ghc_rust_gc_alloc_nonmoving_copy(gct, words as u32, generation);
        }
        let workspace = gct.add(GCT_GENS + generation as usize * WORKSPACE_BYTES);
        let start = read::<*mut usize>(workspace, WS_TODO_FREE);
        let next = start.wrapping_add(words);
        write(workspace, WS_TODO_FREE, next);
        if next > read::<*mut usize>(workspace, WS_TODO_LIM) {
            todo_block_full(words as u32, workspace)
        } else {
            start
        }
    }
}

#[inline]
unsafe fn copy_closure(
    gct: *mut u8,
    slot: *mut *mut u8,
    source: *mut u8,
    info: *mut u8,
    words: usize,
    generation: u32,
    tag: usize,
) {
    unsafe {
        let destination = allocate_copy(gct, words, generation);
        ptr::copy_nonoverlapping(source.cast::<usize>(), destination, words);
        destination.write(info.addr());
        AtomicUsize::from_ptr(source.cast()).store(destination.addr() | 1, Ordering::Relaxed);
        AtomicPtr::from_ptr(slot).store(
            ptr::with_exposed_provenance_mut(destination.addr() | tag),
            Ordering::Relaxed,
        );
    }
}

/// Copy a closure whose size and tag policy are known by its caller.
///
/// # Safety
///
/// `source` contains `words` valid words. `gct` owns its destination workspace.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_copy_fixed(
    gct: *mut u8,
    slot: *mut *mut u8,
    source: *mut u8,
    info: *mut u8,
    words: u32,
    generation: u32,
    tag: usize,
) {
    unsafe { copy_closure(gct, slot, source, info, words as usize, generation, tag) }
}

// Note [Sequential native evacuation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// All mutators and other GC threads are stopped during this collection.
// Ordinary closures can publish a forwarding pointer after copying. Special
// closures require the separate native provider before this entry can link.

/// Evacuate an ordinary heap closure and update its root slot.
///
/// # Safety
///
/// `gct` is the current GC thread and `slot` points to a valid closure root.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8) {
    unsafe {
        let mut tagged = AtomicPtr::from_ptr(slot).load(Ordering::Relaxed);
        loop {
            if tagged.is_null() {
                barf(c"native GC: null closure root".as_ptr());
            }
            let tag = tagged.addr() & TAG_MASK_VALUE;
            let closure = ptr::with_exposed_provenance_mut::<u8>(tagged.addr() & !TAG_MASK_VALUE);
            if !heap_allocated(closure) {
                if AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed)
                {
                    let info = read::<*mut u8>(closure, 0);
                    ghc_rust_gc_evacuate_special(
                        gct,
                        slot,
                        closure,
                        ptr::null_mut(),
                        info,
                        tag,
                        info_type(info),
                    );
                }
                return;
            }
            let descriptor = descriptor_for(closure);
            let block_flags = read::<u16>(descriptor, BDESC_FLAGS) as usize;
            if block_flags
                & (BF_LARGE_VALUE
                    | BF_MARKED_VALUE
                    | BF_EVACUATED_VALUE
                    | BF_COMPACT_VALUE
                    | BF_NONMOVING_VALUE)
                != 0
            {
                if block_flags & BF_EVACUATED_VALUE != 0
                    && block_flags & (BF_COMPACT_VALUE | BF_NONMOVING_VALUE) == 0
                {
                    let block_generation = read::<u16>(descriptor, BDESC_GEN_NO) as u32;
                    if block_generation < read::<u32>(gct, GCT_EVAC_GEN) {
                        write(gct, GCT_FAILED_TO_EVAC, true);
                    }
                } else {
                    let info = read::<*mut u8>(closure, 0);
                    ghc_rust_gc_evacuate_special(
                        gct,
                        slot,
                        closure,
                        descriptor,
                        info,
                        tag,
                        info_type(info),
                    );
                }
                return;
            }

            let destination_generation = read::<u16>(descriptor, BDESC_DEST_NO) as u32;
            let info_word = AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire);
            if info_word & 1 != 0 {
                let forwarded = info_word - 1;
                AtomicPtr::from_ptr(slot).store(
                    ptr::with_exposed_provenance_mut(forwarded | tag),
                    Ordering::Relaxed,
                );
                if destination_generation < read::<u32>(gct, GCT_EVAC_GEN) {
                    let target = ptr::with_exposed_provenance_mut::<u8>(forwarded);
                    let target_generation =
                        read::<u16>(descriptor_for(target), BDESC_GEN_NO) as u32;
                    if target_generation < read::<u32>(gct, GCT_EVAC_GEN) {
                        write(gct, GCT_FAILED_TO_EVAC, true);
                    }
                }
                return;
            }
            let info = ptr::with_exposed_provenance_mut::<u8>(info_word);
            let closure_type = info_type(info) as usize;
            match closure_type {
                TYPE_IND => {
                    tagged = read(closure, IND_INDIRECTEE);
                    AtomicPtr::from_ptr(slot).store(tagged, Ordering::Relaxed);
                }
                TYPE_FUN | TYPE_FUN_0_1 | TYPE_FUN_1_0 | TYPE_FUN_1_1 | TYPE_FUN_2_0
                | TYPE_FUN_0_2 | TYPE_CONSTR | TYPE_CONSTR_NOCAF | TYPE_CONSTR_0_1
                | TYPE_CONSTR_1_0 | TYPE_CONSTR_1_1 | TYPE_CONSTR_2_0 | TYPE_CONSTR_0_2 => {
                    copy_closure(
                        gct,
                        slot,
                        closure,
                        info,
                        closure_size(info, false),
                        destination_generation,
                        tag,
                    );
                    return;
                }
                TYPE_THUNK | TYPE_THUNK_0_1 | TYPE_THUNK_1_0 | TYPE_THUNK_1_1 | TYPE_THUNK_2_0
                | TYPE_THUNK_0_2 => {
                    copy_closure(
                        gct,
                        slot,
                        closure,
                        info,
                        closure_size(info, true),
                        destination_generation,
                        0,
                    );
                    return;
                }
                TYPE_MUT_VAR_CLEAN | TYPE_MUT_VAR_DIRTY | TYPE_MVAR_CLEAN | TYPE_MVAR_DIRTY
                | TYPE_TVAR | TYPE_BLOCKING_QUEUE | TYPE_WEAK | TYPE_PRIM | TYPE_MUT_PRIM => {
                    copy_closure(
                        gct,
                        slot,
                        closure,
                        info,
                        closure_size(info, false),
                        destination_generation,
                        0,
                    );
                    return;
                }
                TYPE_WHITEHOLE | TYPE_BLACKHOLE | _ => {
                    if ghc_rust_gc_evacuate_special(
                        gct,
                        slot,
                        closure,
                        descriptor,
                        info,
                        tag,
                        closure_type as u32,
                    ) {
                        tagged = AtomicPtr::from_ptr(slot).load(Ordering::Relaxed);
                    } else {
                        return;
                    }
                }
            }
        }
    }
}
