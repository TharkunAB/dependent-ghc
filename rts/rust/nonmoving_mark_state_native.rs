#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU16, Ordering};

include!(env!("NONMOVING_MARK_STATE_LAYOUT_RS"));

#[repr(C)]
pub struct NonmovingHeap {
    allocators: *mut u8,
    free: *mut u8,
    saved_free: *mut u8,
    n_caps: u32,
    sweep_list: *mut u8,
}
const _: [(); HEAP_BYTES] = [(); size_of::<NonmovingHeap>()];

#[unsafe(no_mangle)]
pub static mut nonmovingHeap: NonmovingHeap = NonmovingHeap {
    allocators: ptr::null_mut(),
    free: ptr::null_mut(),
    saved_free: ptr::null_mut(),
    n_caps: 0,
    sweep_list: ptr::null_mut(),
};
#[unsafe(no_mangle)]
pub static mut nonmovingMarkEpoch: u8 = 1;
#[unsafe(no_mangle)]
pub static mut nonmoving_large_objects: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_marked_large_objects: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut n_nonmoving_large_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut n_nonmoving_marked_large_blocks: usize = 0;

static LARGE_LIST_LOCK: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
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

struct LargeListGuard;

impl LargeListGuard {
    fn acquire() -> Self {
        while LARGE_LIST_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for LargeListGuard {
    fn drop(&mut self) {
        LARGE_LIST_LOCK.store(false, Ordering::Release);
    }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

unsafe fn mark_slot(pointer: *mut u8) -> *mut u8 {
    unsafe {
        let segment_addr = pointer.addr() & !SEGMENT_MASK_VALUE;
        let segment = ptr::with_exposed_provenance_mut::<u8>(segment_addr);
        let descriptor = descriptor_for(segment);
        let allocator_index = read::<u16>(descriptor, BDESC_ALLOCATOR_IDX) as usize;
        let allocators = nonmovingHeap.allocators;
        if allocators.is_null() {
            barf(c"native nonmoving mark: allocators are not initialized".as_ptr());
        }
        let allocator = allocators.add(allocator_index * ALLOCATOR_BYTES);
        let block_size = read::<u16>(allocator, ALLOCATOR_BLOCK_SIZE) as usize;
        let block_count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT) as usize;
        if block_size == 0 || block_count == 0 {
            barf(c"native nonmoving mark: invalid segment allocator".as_ptr());
        }
        let start = (segment_addr + SEGMENT_HEADER_BYTES + block_count + size_of::<usize>() - 1)
            & !(size_of::<usize>() - 1);
        let Some(offset) = pointer.addr().checked_sub(start) else {
            barf(c"native nonmoving mark: closure precedes segment data".as_ptr());
        };
        let index = offset / block_size;
        if index >= block_count {
            barf(c"native nonmoving mark: closure exceeds segment data".as_ptr());
        }
        segment.add(SEGMENT_BITMAP + index)
    }
}

unsafe fn mark_large(descriptor: *mut u8) {
    unsafe {
        let _guard = LargeListGuard::acquire();
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast());
        let old_flags = flags.load(Ordering::Acquire) as usize;
        if old_flags & BF_MARKED_VALUE != 0 {
            return;
        }
        if old_flags & BF_NONMOVING_SWEEPING_VALUE == 0 {
            barf(c"native nonmoving mark: large block is not sweeping".as_ptr());
        }
        flags.store((old_flags | BF_MARKED_VALUE) as u16, Ordering::Release);
        let previous = read::<*mut u8>(descriptor, BDESC_BACK);
        let next = read::<*mut u8>(descriptor, BDESC_LINK);
        if previous.is_null() {
            if nonmoving_large_objects != descriptor {
                barf(c"native nonmoving mark: large block is not in old list".as_ptr());
            }
            nonmoving_large_objects = next;
        } else {
            write(previous, BDESC_LINK, next);
        }
        if !next.is_null() {
            write(next, BDESC_BACK, previous);
        }
        let marked = nonmoving_marked_large_objects;
        write(descriptor, BDESC_LINK, marked);
        write(descriptor, BDESC_BACK, ptr::null_mut::<u8>());
        if !marked.is_null() {
            write(marked, BDESC_BACK, descriptor);
        }
        nonmoving_marked_large_objects = descriptor;
        let blocks = read::<u32>(descriptor, BDESC_BLOCKS) as usize;
        n_nonmoving_large_blocks =
            n_nonmoving_large_blocks
                .checked_sub(blocks)
                .unwrap_or_else(|| {
                    barf(c"native nonmoving mark: large block count underflow".as_ptr())
                });
        n_nonmoving_marked_large_blocks = n_nonmoving_marked_large_blocks
            .checked_add(blocks)
            .unwrap_or_else(|| {
                barf(c"native nonmoving mark: marked block count overflow".as_ptr())
            });
    }
}

// Note [Nonmoving mark publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A stack or TSO must finish tracing before it publishes its mark bit.
// Segment marks use the current epoch. Large blocks move to the marked list
// under one lock so a concurrent marker cannot move a block twice.

/// Test whether an old-generation closure still needs a mark.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_needs_mark(closure: *mut u8) -> bool {
    unsafe {
        let descriptor = descriptor_for(closure);
        if read::<*mut u8>(descriptor, BDESC_GEN) != oldest_gen {
            return false;
        }
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire)
            as usize;
        if flags & BF_LARGE_VALUE != 0 {
            flags & BF_NONMOVING_SWEEPING_VALUE != 0 && flags & BF_MARKED_VALUE == 0
        } else {
            let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire);
            AtomicU8::from_ptr(mark_slot(closure)).load(Ordering::Acquire) != epoch
        }
    }
}

/// Publish the mark after a write barrier has traced a closure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_finish_mark(closure: *mut u8) {
    unsafe {
        let descriptor = descriptor_for(closure);
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire)
            as usize;
        if flags & BF_LARGE_VALUE != 0 {
            mark_large(descriptor);
        } else {
            let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire);
            AtomicU8::from_ptr(mark_slot(closure)).store(epoch, Ordering::Release);
        }
    }
}
