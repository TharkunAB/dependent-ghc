#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

include!(env!("GC_MUT_LIST_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static major_gc: bool;
    static mut N: u32;
    static stg_MUT_ARR_PTRS_CLEAN_info: u8;
    static stg_MUT_ARR_PTRS_DIRTY_info: u8;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_one(gct: *mut u8, closure: *mut usize, scan_srt: bool) -> bool;
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_nonmoving_scavenge_one(gct: *mut u8, closure: *mut usize);
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
    fn freeGroup(descriptor: *mut c_void);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn scan_marked_array(gct: *mut u8, closure: *mut u8) {
    unsafe {
        let saved_eager = read::<bool>(gct, GCT_EAGER_PROMOTION);
        write(gct, GCT_EAGER_PROMOTION, false);
        let count = read::<usize>(closure, MUT_ARR_PTRS);
        let payload = closure.add(MUT_ARR_PAYLOAD).cast::<*mut u8>();
        let cards = payload.add(count).cast::<u8>();
        let card_count = count
            .checked_add((1 << MUT_ARR_CARD_BITS) - 1)
            .unwrap_or_else(|| barf(c"native GC: invalid mutable array length".as_ptr()))
            >> MUT_ARR_CARD_BITS;
        let mut any_failed = false;
        for card in 0..card_count {
            let card_slot = cards.add(card);
            if card_slot.read() == 0 {
                continue;
            }
            let first = card << MUT_ARR_CARD_BITS;
            let last = core::cmp::min(first.saturating_add(1 << MUT_ARR_CARD_BITS), count);
            for index in first..last {
                ghc_rust_gc_evacuate_root(gct, payload.add(index));
            }
            let failed = read::<bool>(gct, GCT_FAILED_TO_EVAC);
            if failed {
                any_failed = true;
                write(gct, GCT_FAILED_TO_EVAC, false);
            } else {
                card_slot.write(0);
            }
        }
        let info = if any_failed {
            ptr::addr_of!(stg_MUT_ARR_PTRS_DIRTY_info).addr()
        } else {
            ptr::addr_of!(stg_MUT_ARR_PTRS_CLEAN_info).addr()
        };
        AtomicUsize::from_ptr(closure.cast()).store(info, Ordering::Release);
        write(gct, GCT_FAILED_TO_EVAC, false);
        write(gct, GCT_EAGER_PROMOTION, saved_eager);
    }
}

unsafe fn scan_list(gct: *mut u8, mut block: *mut u8, generation: *mut u8, nonmoving: bool) {
    unsafe {
        let generation_no = read::<u32>(generation, GEN_NO);
        write(gct, GCT_EVAC_GEN, generation_no);
        while !block.is_null() {
            let mut slot = read::<*mut usize>(block, BDESC_START);
            let end = read::<*mut usize>(block, BDESC_FREE);
            while slot < end {
                let closure = ptr::with_exposed_provenance_mut::<usize>(slot.read());
                let info = ptr::with_exposed_provenance_mut::<u8>(
                    AtomicUsize::from_ptr(closure).load(Ordering::Acquire),
                );
                let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
                match kind {
                    TYPE_MUT_ARR_PTRS_CLEAN | TYPE_SMALL_MUT_ARR_PTRS_CLEAN => {
                        ghc_rust_gc_record_mutable(gct, closure.cast(), generation_no);
                    }
                    TYPE_MUT_ARR_PTRS_DIRTY => {
                        scan_marked_array(gct, closure.cast());
                        ghc_rust_gc_record_mutable(gct, closure.cast(), generation_no);
                    }
                    #[cfg(ghc_rts_threaded)]
                    _ if nonmoving => ghc_rust_gc_nonmoving_scavenge_one(gct, closure),
                    _ => {
                        if ghc_rust_gc_scavenge_one(gct, closure, false) {
                            ghc_rust_gc_record_mutable(gct, closure.cast(), generation_no);
                        }
                    }
                }
                slot = slot.add(1);
            }
            block = read::<*mut u8>(block, BDESC_LINK);
        }
    }
}

unsafe fn scan_and_free(
    gct: *mut u8,
    lists: *mut *mut u8,
    index: usize,
    generation: *mut u8,
    nonmoving: bool,
) {
    unsafe {
        let head = lists.add(index).read();
        scan_list(gct, head, generation, nonmoving);
        let mut current = head;
        while !current.is_null() {
            let next = read::<*mut u8>(current, BDESC_LINK);
            freeGroup(current.cast());
            current = next;
        }
        lists.add(index).write(ptr::null_mut());
    }
}

// Note [Native mutable-list roots]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Older generations keep mutable objects as roots of a minor GC. A dirty
// pointer array scans only marked cards. Release each saved list after it is
// scanned; new mutable records go to the current generation's list.

/// Scan and release one capability's saved mutable lists.
///
/// # Safety
///
/// `cap` and `gct` belong to a stopped collector cycle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_capability_mut_lists(cap: *mut u8, gct: *mut u8) {
    unsafe {
        let lists = read::<*mut *mut u8>(cap, CAP_SAVED_MUT_LISTS);
        let nonmoving = ptr::addr_of!(RtsFlags)
            .add(FLAGS_NONMOVING)
            .cast::<bool>()
            .read()
            && AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed);
        if nonmoving {
            let oldest = oldest_gen;
            let index = read::<u32>(oldest, GEN_NO) as usize;
            scan_and_free(gct, lists, index, oldest, true);
            return;
        }
        let count = ptr::addr_of!(RtsFlags)
            .add(FLAGS_GENERATIONS)
            .cast::<u32>()
            .read();
        if count == 0 {
            return;
        }
        let mut index = count - 1;
        while index > N {
            let generation = generations.add(index as usize * GEN_BYTES);
            scan_and_free(gct, lists, index as usize, generation, false);
            index -= 1;
        }
    }
}
