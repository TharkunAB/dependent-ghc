#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("NONMOVING_MARK_DRAIN_LAYOUT_RS"));

type TraceOne = unsafe extern "C" fn(*mut u8, *mut u8, *mut *mut u8);

unsafe extern "C" {
    fn ghc_rust_nonmoving_take_upd_rem_set_blocks() -> *mut u8;
    fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8);
    fn freeGroup(descriptor: *mut c_void);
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

// Note [Sequential mark queue drain]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The queue owns one empty block after draining. When it empties, take any
// published update blocks and replace that empty block. Process pointer-array
// entries in one pass. This uses more queue space than the C chunked loop.

/// Drain every queued nonmoving root through the supplied closure tracer.
///
/// # Safety
///
/// `queue` owns its blocks. `trace_one` marks a closure and queues its fields.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_drain_mark_queue(queue: *mut u8, trace_one: TraceOne) {
    unsafe {
        loop {
            let block = read::<*mut u8>(queue, QUEUE_BLOCKS);
            let top = read::<*mut u8>(queue, QUEUE_TOP);
            let head = read::<u32>(top, BLOCK_HEAD);
            if head == 0 {
                let previous = read::<*mut u8>(block, BDESC_LINK);
                if !previous.is_null() {
                    write(queue, QUEUE_BLOCKS, previous);
                    write(queue, QUEUE_TOP, read::<*mut u8>(previous, BDESC_START));
                    freeGroup(block.cast());
                    continue;
                }
                let published = ghc_rust_nonmoving_take_upd_rem_set_blocks();
                if published.is_null() {
                    return;
                }
                write(queue, QUEUE_BLOCKS, published);
                write(queue, QUEUE_TOP, read::<*mut u8>(published, BDESC_START));
                freeGroup(block.cast());
                continue;
            }
            let next = head - 1;
            write(top, BLOCK_HEAD, next);
            let entry = top.add(BLOCK_ENTRIES + next as usize * ENTRY_BYTES);
            let tagged = read::<usize>(entry, 0);
            let closure = ptr::with_exposed_provenance_mut::<u8>(tagged & !TAG_MASK_VALUE);
            match tagged & TAG_MASK_VALUE {
                MARK_CLOSURE_VALUE => {
                    let origin = read::<*mut *mut u8>(entry, core::mem::size_of::<usize>());
                    trace_one(queue, closure, origin);
                }
                MARK_ARRAY_VALUE => {
                    let array = closure;
                    let start = read::<usize>(entry, core::mem::size_of::<usize>());
                    let count = read::<usize>(array, ARRAY_PTRS);
                    if start > count {
                        barf(c"native nonmoving mark: invalid array position".as_ptr());
                    }
                    for index in start..count {
                        let slot = array
                            .add(ARRAY_PAYLOAD + index * core::mem::size_of::<usize>())
                            .cast::<*mut u8>();
                        let pointer = AtomicPtr::from_ptr(slot).load(Ordering::Acquire);
                        markQueuePushClosure_(queue, pointer);
                    }
                }
                _ => barf(c"native nonmoving mark: invalid queue entry".as_ptr()),
            }
        }
    }
}
