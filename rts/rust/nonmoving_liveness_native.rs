#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU8, AtomicU16, AtomicU32, Ordering};

include!(env!("NONMOVING_LIVENESS_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut nonmoving_weak_ptr_list: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_large_words: usize = 0;
#[unsafe(no_mangle)]
pub static mut nonmoving_compact_words: usize = 0;
#[unsafe(no_mangle)]
pub static mut concurrent_worker_state: u32 = 0;

unsafe extern "C" {
    static mblock_address_space: u8;
    static nonmovingHeap: u8;
    static mut nonmovingMarkEpoch: u8;
    static mut oldest_gen: *mut u8;
    fn ghc_rust_nonmoving_is_alive(
        closure: *mut u8,
        flags: u16,
        segment_info: *const u8,
        allocators: *const u8,
        epoch: u8,
    ) -> bool;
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

// Note [Nonmoving snapshot liveness]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Static objects stay live. A heap object uses the mark of the current epoch.
// The segment helper also retains a new allocation above next_free_snap when
// its mark byte is zero. This query runs after marking and before sweeping.

/// Test whether a closure survived the nonmoving collection's snapshot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingIsAlive(closure: *mut u8) -> bool {
    unsafe {
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_BEGIN);
        let end = read::<usize>(range, HEAP_END);
        if closure.addr() < begin || closure.addr() >= end {
            return true;
        }
        let descriptor = descriptor_for(closure);
        let flags = AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire);
        if flags as usize & BF_NONMOVING_VALUE == 0 {
            barf(c"native nonmoving liveness: closure is outside nonmoving heap".as_ptr());
        }
        let allocators = read::<*const u8>(ptr::addr_of!(nonmovingHeap), HEAP_ALLOCATORS);
        let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire);
        ghc_rust_nonmoving_is_alive(
            closure,
            flags,
            descriptor.add(BDESC_SEGMENT_INFO),
            allocators,
            epoch,
        )
    }
}

/// Report whether the concurrent nonmoving worker is marking.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingConcurrentMarkIsRunning() -> bool {
    unsafe { AtomicU32::from_ptr(&raw mut concurrent_worker_state).load(Ordering::Acquire) == 1 }
}

/// Add nonmoving live words to the collector's uncopied total.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_nonmoving_live_words(
    _copied: *mut usize,
    uncopied: *mut usize,
) {
    unsafe {
        let oldest = AtomicPtr::from_ptr(&raw mut oldest_gen).load(Ordering::Relaxed);
        let estimate = read::<usize>(oldest, GEN_LIVE_ESTIMATE);
        let segment_words = if estimate != 0 {
            estimate
        } else {
            read::<usize>(oldest, GEN_N_WORDS)
        };
        let total = segment_words
            .wrapping_add(nonmoving_large_words)
            .wrapping_add(nonmoving_compact_words);
        uncopied.write(uncopied.read().wrapping_add(total));
    }
}
