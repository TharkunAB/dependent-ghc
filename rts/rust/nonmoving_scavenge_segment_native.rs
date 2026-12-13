#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU8, Ordering};

include!(env!("NONMOVING_SCAVENGE_SEGMENT_LAYOUT_RS"));

unsafe extern "C" {
    static nonmovingHeap: u8;
    static mut oldest_gen: *mut u8;
    fn ghc_rust_gc_nonmoving_scavenge_one(gct: *mut u8, closure: *mut usize);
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

// Note [Scavenge newly evacuated segment objects]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The scan pointer starts at the first object evacuated in this collection.
// Advance it to the old allocation end before scanning. A nested evacuation
// can then add the segment to the to-do list again without losing that work.

/// Drain one nonmoving segment from a GC workspace.
///
/// # Safety
///
/// `gct` owns `workspace`; its to-do segment belongs to the oldest generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_nonmoving_segment(gct: *mut u8, workspace: *mut u8) {
    unsafe {
        let segment = read::<*mut u8>(workspace, WS_TODO_SEG);
        if segment.addr() == END_NONMOVING_TODO_VALUE {
            barf(c"native nonmoving scavenge: no segment to scan".as_ptr());
        }
        let next = read::<*mut u8>(segment, SEGMENT_TODO_LINK);
        write(workspace, WS_TODO_SEG, next);
        write(segment, SEGMENT_TODO_LINK, ptr::null_mut::<u8>());
        write(gct, GCT_EVAC_GEN, read::<u32>(oldest_gen, GEN_NO));
        write(gct, GCT_FAILED_TO_EVAC, false);

        let descriptor = descriptor_for(segment);
        let index = read::<u16>(descriptor, BDESC_ALLOCATOR_IDX) as usize;
        let allocators = read::<*mut u8>(ptr::addr_of!(nonmovingHeap), HEAP_ALLOCATORS);
        if allocators.is_null() {
            barf(c"native nonmoving scavenge: allocators are not initialized".as_ptr());
        }
        let allocator = allocators.add(index * ALLOCATOR_BYTES);
        let block_size = read::<u16>(allocator, ALLOCATOR_BLOCK_SIZE) as usize;
        let block_count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT) as usize;
        let next_free = read::<u16>(segment, SEGMENT_NEXT_FREE) as usize;
        if block_size == 0 || next_free > block_count {
            barf(c"native nonmoving scavenge: invalid segment bounds".as_ptr());
        }
        let start = (segment.addr() + SEGMENT_HEADER_BYTES + block_count + size_of::<usize>() - 1)
            & !(size_of::<usize>() - 1);
        let end = start + next_free * block_size;
        let scan = read::<*mut u8>(descriptor, BDESC_SCAN);
        if scan.addr() < start || scan.addr() > end || (scan.addr() - start) % block_size != 0 {
            barf(c"native nonmoving scavenge: invalid scan pointer".as_ptr());
        }
        AtomicPtr::from_ptr(descriptor.add(BDESC_SCAN).cast::<*mut u8>())
            .store(ptr::with_exposed_provenance_mut(end), Ordering::Release);
        let mut current = scan;
        let mut block = (scan.addr() - start) / block_size;
        while current.addr() < end {
            if AtomicU8::from_ptr(segment.add(SEGMENT_BITMAP + block)).load(Ordering::Acquire) == 0
            {
                ghc_rust_gc_nonmoving_scavenge_one(gct, current.cast());
            }
            current = current.add(block_size);
            block += 1;
        }
    }
}
