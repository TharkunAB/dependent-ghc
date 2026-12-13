#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicU16, Ordering};

include!(env!("NONMOVING_STABLE_NAME_SWEEP_LAYOUT_RS"));

unsafe extern "C" {
    static mblock_address_space: u8;
    static nonmovingHeap: u8;
    fn nonmovingIsAlive(closure: *mut u8) -> bool;
    fn ghc_rust_sweep_stable_name_table_with(is_alive: unsafe extern "C" fn(*mut c_void) -> bool);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Stable names outside the nonmoving snapshot]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A closure allocated after the snapshot did not enter this mark cycle.
// Retain its stable name even when its mark bit is clear. Only use the
// nonmoving liveness predicate for closures in the snapshot being swept.

unsafe extern "C" fn alive_in_snapshot(closure: *mut c_void) -> bool {
    unsafe {
        let pointer = closure.cast::<u8>();
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_BEGIN);
        let end = read::<usize>(range, HEAP_END);
        if pointer.addr() < begin || pointer.addr() >= end {
            return true;
        }
        let descriptor = descriptor_for(pointer);
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire)
            as usize;
        if flags & BF_NONMOVING_SWEEPING_VALUE != 0 {
            return nonmovingIsAlive(pointer);
        }
        if flags & (BF_LARGE_VALUE | BF_COMPACT_VALUE) != 0 {
            return true;
        }
        if flags & BF_NONMOVING_VALUE == 0 {
            return true;
        }
        let segment = ptr::with_exposed_provenance_mut::<u8>(pointer.addr() & !SEGMENT_MASK_VALUE);
        let index = read::<u16>(descriptor, BDESC_ALLOCATOR_IDX) as usize;
        let allocators = read::<*const u8>(ptr::addr_of!(nonmovingHeap), HEAP_ALLOCATORS);
        let allocator = allocators.add(index * ALLOCATOR_BYTES);
        let count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT);
        let segment_descriptor = descriptor_for(segment);
        let snapshot = read::<u16>(segment_descriptor, BDESC_NEXT_FREE_SNAP);
        if snapshot >= count {
            nonmovingIsAlive(pointer)
        } else {
            true
        }
    }
}

/// Sweep stable names whose referents died in the nonmoving snapshot.
///
/// # Safety
///
/// The marker has finished and the table helper holds its own mutex.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_sweep_stable_names() {
    unsafe { ghc_rust_sweep_stable_name_table_with(alive_in_snapshot) }
}
