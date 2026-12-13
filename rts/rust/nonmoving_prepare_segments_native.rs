#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("NONMOVING_PREPARE_SEGMENTS_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut nonmoving_alloca_cnt: u8 = 0;

unsafe extern "C" {
    static mut nonmovingHeap: u8;
    static mut capabilities: *mut *mut u8;
    fn barf(format: *const c_char, ...) -> !;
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
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Sequential segment snapshot]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Stop mutators before recording current-segment boundaries. Move filled
// segments directly to the sweep list because this collector marks without
// resuming mutators. The marker must visit every segment before sweep.

/// Snapshot nonmoving segments before the sequential mark phase.
///
/// # Safety
///
/// The collector owns all capabilities and allocator lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_prepare_segments() {
    unsafe {
        let heap = ptr::addr_of_mut!(nonmovingHeap);
        let allocators = read::<*mut u8>(heap, HEAP_ALLOCATORS);
        if allocators.is_null() || nonmoving_alloca_cnt == 0 {
            barf(c"native nonmoving segments: allocator table is incomplete".as_ptr());
        }
        let cap_count = read::<u32>(heap, HEAP_N_CAPS) as usize;
        for index in 0..nonmoving_alloca_cnt as usize {
            let allocator = allocators.add(index * ALLOCATOR_BYTES);
            for cap_index in 0..cap_count {
                let cap = AtomicPtr::from_ptr(capabilities.add(cap_index)).load(Ordering::Acquire);
                let current = read::<*mut *mut u8>(cap, CAP_CURRENT_SEGMENTS);
                if current.is_null() {
                    barf(c"native nonmoving segments: capability has no current segments".as_ptr());
                }
                let segment = current.add(index).read();
                if segment.is_null() {
                    barf(c"native nonmoving segments: current segment is null".as_ptr());
                }
                let descriptor = descriptor_for(segment);
                write(
                    descriptor,
                    BDESC_NEXT_FREE_SNAP,
                    read::<u16>(segment, SEGMENT_NEXT_FREE),
                );
            }
            let filled = read::<*mut u8>(allocator, ALLOCATOR_FILLED);
            if !read::<*mut u8>(allocator, ALLOCATOR_SAVED_FILLED).is_null() {
                barf(c"native nonmoving segments: saved filled list is not empty".as_ptr());
            }
            write(allocator, ALLOCATOR_FILLED, ptr::null_mut::<u8>());
            let mut segment = filled;
            while !segment.is_null() {
                let next = read::<*mut u8>(segment, SEGMENT_LINK);
                let descriptor = descriptor_for(segment);
                write(
                    descriptor,
                    BDESC_NEXT_FREE_SNAP,
                    read::<u16>(segment, SEGMENT_NEXT_FREE),
                );
                write(
                    segment,
                    SEGMENT_LINK,
                    read::<*mut u8>(heap, HEAP_SWEEP_LIST),
                );
                write(heap, HEAP_SWEEP_LIST, segment);
                segment = next;
            }
        }
    }
}
