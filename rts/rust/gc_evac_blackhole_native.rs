#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("GC_EVAC_BLACKHOLE_LAYOUT_RS"));

unsafe extern "C" {
    static mblock_address_space: u8;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_special(
        gct: *mut u8,
        slot: *mut *mut u8,
        closure: *mut u8,
        descriptor: *mut u8,
        info: *mut u8,
        tag: usize,
        closure_type: u32,
    ) -> bool;
    fn ghc_rust_gc_copy_fixed(
        gct: *mut u8,
        slot: *mut *mut u8,
        source: *mut u8,
        info: *mut u8,
        words: u32,
        generation: u32,
        tag: usize,
    );
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn descriptor_for(closure: *mut u8) -> *mut u8 {
    let address = closure.addr();
    let descriptor = ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT)
        | (address & !MBLOCK_MASK_VALUE);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Update frame blackhole root]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// An update frame must keep its blackhole even if another thread changed
// that object to an IND. Copy the two-word object without following the IND.
// The later update still has the original address to update.

/// Evacuate the blackhole named by an update frame.
///
/// # Safety
///
/// `slot` points to an untagged heap blackhole or its updated IND.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_blackhole(gct: *mut u8, slot: *mut *mut u8) {
    unsafe {
        let closure = AtomicPtr::from_ptr(slot).load(Ordering::Relaxed);
        if closure.is_null() || closure.addr() & TAG_MASK_VALUE != 0 {
            barf(c"native GC: invalid update-frame blackhole".as_ptr());
        }
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_BEGIN);
        let end = read::<usize>(range, HEAP_END);
        if closure.addr() < begin || closure.addr() >= end {
            barf(c"native GC: update-frame blackhole outside heap".as_ptr());
        }
        let descriptor = descriptor_for(closure);
        let flags = read::<u16>(descriptor, BDESC_FLAGS) as usize;
        if flags & BF_COMPACT_VALUE != 0 {
            barf(c"native GC: update-frame blackhole in compact region".as_ptr());
        }
        if flags & (BF_LARGE_VALUE | BF_MARKED_VALUE | BF_EVACUATED_VALUE | BF_NONMOVING_VALUE) != 0
        {
            let info = ptr::with_exposed_provenance_mut::<u8>(
                AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire),
            );
            ghc_rust_gc_evacuate_special(
                gct,
                slot,
                closure,
                descriptor,
                info,
                0,
                TYPE_BLACKHOLE as u32,
            );
            return;
        }
        let destination_generation = read::<u16>(descriptor, BDESC_DEST_NO) as u32;
        let info_word = AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire);
        if info_word & 1 != 0 {
            let forwarded = ptr::with_exposed_provenance_mut::<u8>(info_word - 1);
            AtomicPtr::from_ptr(slot).store(forwarded, Ordering::Relaxed);
            if destination_generation < read::<u32>(gct, GCT_EVAC_GEN)
                && (read::<u16>(descriptor_for(forwarded), BDESC_GEN_NO) as u32)
                    < read::<u32>(gct, GCT_EVAC_GEN)
            {
                gct.add(GCT_FAILED_TO_EVAC).cast::<bool>().write(true);
            }
            return;
        }
        let info = ptr::with_exposed_provenance_mut::<u8>(info_word);
        ghc_rust_gc_copy_fixed(
            gct,
            slot,
            closure,
            info,
            IND_WORDS as u32,
            destination_generation,
            0,
        );
    }
}
