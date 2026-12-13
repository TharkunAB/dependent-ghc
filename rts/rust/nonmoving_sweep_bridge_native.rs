#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU16, Ordering};

include!(env!("NONMOVING_SWEEP_BRIDGE_LAYOUT_RS"));

unsafe extern "C" {
    static mut nonmovingHeap: u8;
    static mut oldest_gen: *mut u8;
    fn recordMutableCap(closure: *const u8, cap: *mut u8, generation: u32);
    fn sched_yield() -> c_int;
    fn barf(format: *const c_char, ...) -> !;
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

unsafe fn publish(head: *mut *mut u8, segment: *mut u8) {
    unsafe {
        let atomic = AtomicPtr::from_ptr(head);
        loop {
            let old = atomic.load(Ordering::Acquire);
            segment.add(SEGMENT_LINK).cast::<*mut u8>().write(old);
            if atomic
                .compare_exchange_weak(old, segment, Ordering::Release, Ordering::Relaxed)
                .is_ok()
            {
                return;
            }
        }
    }
}

// Note [Native nonmoving sweep publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The sweeper removes a segment from sweep_list before calling this adapter.
// Publish its completed bitmap to exactly one destination list with a release
// operation. A mutator can then acquire the segment from that list.

/// Return the descriptor for a segment being swept.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_sweeping_descriptor(segment: *mut u8) -> *mut u8 {
    unsafe {
        let descriptor = descriptor_for(segment);
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire)
            as usize;
        if flags & BF_NONMOVING_SWEEPING_VALUE == 0 {
            barf(c"native nonmoving sweep: descriptor is not sweeping".as_ptr());
        }
        descriptor
    }
}

/// Publish a swept segment to its free, active, or filled list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_publish_swept_segment(segment: *mut u8, result: u32) {
    unsafe {
        let heap = ptr::addr_of_mut!(nonmovingHeap);
        let head = match result {
            0 => heap.add(HEAP_FREE).cast::<*mut u8>(),
            1 | 2 => {
                let descriptor = descriptor_for(segment);
                let index = read::<u16>(descriptor, BDESC_ALLOCATOR_IDX) as usize;
                let allocators = read::<*mut u8>(heap, HEAP_ALLOCATORS);
                if allocators.is_null() {
                    barf(c"native nonmoving sweep: allocators are not initialized".as_ptr());
                }
                let allocator = allocators.add(index * ALLOCATOR_BYTES);
                let offset = if result == 1 {
                    ALLOCATOR_ACTIVE
                } else {
                    ALLOCATOR_FILLED
                };
                allocator.add(offset).cast::<*mut u8>()
            }
            _ => barf(c"native nonmoving sweep: invalid segment result".as_ptr()),
        };
        publish(head, segment);
    }
}

/// Yield after a bounded run of large-object frees.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_yield_large_sweep_lock() {
    unsafe {
        sched_yield();
    }
}

/// Extend the current capability's old-generation mutable list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_record_mutable(closure: *mut u8, cap: *mut u8) {
    unsafe {
        let generation = read::<u32>(oldest_gen, GEN_NO);
        recordMutableCap(closure, cap, generation);
    }
}
