#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;

include!(env!("GC_RESIZE_NURSERY_LAYOUT_RS"));

static mut G0_PCNT_KEPT: usize = 30;

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut n_nurseries: u32;
    static mut nurseries: *mut u8;
    static mut generations: *mut u8;
    static N: u32;
    static mut heap_overflow: bool;
    static ghc_rust_gc_copied_words: usize;
    fn ghc_rust_alloc_nursery(blocks: usize, tail: *mut u8) -> *mut u8;
    fn freeGroup(descriptor: *mut c_void);
    fn countNurseryBlocks() -> usize;
    fn calcNeeded(force_major: bool, needed: *mut usize) -> usize;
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

unsafe fn resize_each(blocks: usize) {
    unsafe {
        if blocks == 0 {
            barf(c"native GC: zero nursery blocks".as_ptr());
        }
        for index in 0..n_nurseries as usize {
            let nursery = nurseries.add(index * NURSERY_BYTES);
            let mut current = read::<usize>(nursery, NURSERY_N_BLOCKS);
            if current == blocks {
                continue;
            }
            let mut head = read::<*mut u8>(nursery, NURSERY_BLOCKS);
            if current < blocks {
                head = ghc_rust_alloc_nursery(blocks - current, head);
            } else {
                while current > blocks {
                    if head.is_null() {
                        barf(c"native GC: short nursery chain".as_ptr());
                    }
                    let next = read::<*mut u8>(head, BDESC_LINK);
                    if !next.is_null() {
                        write(next, BDESC_BACK, ptr::null_mut::<u8>());
                    }
                    current = current.saturating_sub(read::<u32>(head, BDESC_BLOCKS) as usize);
                    freeGroup(head.cast());
                    head = next;
                }
                if current < blocks {
                    head = ghc_rust_alloc_nursery(blocks - current, head);
                }
            }
            write(nursery, NURSERY_BLOCKS, head);
            write(nursery, NURSERY_N_BLOCKS, blocks);
        }
    }
}

// Note [Native nursery resize]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The storage allocator creates and links nursery block descriptors. Grow or
// shrink each nursery before resetNurseries assigns them to capabilities.

/// Resize the nursery set to a total block count.
///
/// # Safety
///
/// The collector owns the nursery descriptors and storage allocator lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resizeNurseries(blocks: usize) {
    unsafe {
        let count = n_nurseries as usize;
        if count == 0 {
            barf(c"native GC: no nurseries".as_ptr());
        }
        resize_each(blocks / count);
    }
}

/// Restore the configured fixed nursery size.
///
/// # Safety
///
/// The collector owns the nursery descriptors and storage allocator lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resizeNurseriesFixed() {
    unsafe {
        let flags = ptr::addr_of!(RtsFlags);
        let chunk = read::<i32>(flags, FLAGS_NURSERY_CHUNK);
        let blocks = if chunk == 0 {
            read::<u32>(flags, FLAGS_MIN_ALLOC) as usize
        } else if chunk > 0 {
            chunk as usize
        } else {
            barf(c"native GC: invalid nursery chunk size".as_ptr());
        };
        resize_each(blocks);
    }
}

/// Choose and apply the nursery size after a collection.
///
/// # Safety
///
/// The collector owns generation and nursery metadata.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_resize_nursery() {
    unsafe {
        let flags = ptr::addr_of!(RtsFlags);
        let min_nursery =
            (read::<u32>(flags, FLAGS_MIN_ALLOC) as usize).saturating_mul(n_capabilities as usize);
        if read::<u32>(flags, FLAGS_GENERATIONS) == 1 {
            let mut blocks = read::<usize>(generations, GEN_N_BLOCKS);
            let max = read::<u32>(flags, FLAGS_MAX_HEAP) as usize;
            let factor = read::<f64>(flags, FLAGS_OLD_FACTOR);
            if max != 0 && (blocks as f64) * factor * 2.0 > max as f64 {
                let adjusted = max as i64 - (2 * blocks) as i64;
                let pc_free = (adjusted * 100) / max as i64;
                if adjusted <= 0 || (pc_free as f64) < read::<f64>(flags, FLAGS_PC_FREE) {
                    heap_overflow = true;
                    return;
                }
                blocks = adjusted as usize;
            } else {
                blocks = ((blocks as f64) * factor) as usize;
                blocks = blocks.max(min_nursery);
            }
            resizeNurseries(blocks);
        } else {
            let suggestion = read::<u32>(flags, FLAGS_SUGGESTION) as usize;
            if suggestion == 0 {
                resizeNurseriesFixed();
                return;
            }
            let mut needed = 0usize;
            calcNeeded(false, &raw mut needed);
            if N == 0 {
                let nursery_blocks = countNurseryBlocks();
                if nursery_blocks != 0 {
                    G0_PCNT_KEPT =
                        ((ghc_rust_gc_copied_words / (BLOCK_WORDS - 10)) * 100) / nursery_blocks;
                }
            }
            let denominator = 100usize.saturating_add(G0_PCNT_KEPT);
            if denominator == 0 || denominator > i64::MAX as usize {
                heap_overflow = true;
                return;
            }
            let numerator = (suggestion as i64 - needed as i64).saturating_mul(100);
            let estimate = if numerator >= 0 {
                (numerator as u64 / denominator as u64) as i64
            } else {
                -((numerator.unsigned_abs() / denominator as u64) as i64)
            };
            let blocks = (estimate.max(min_nursery as i64)) as usize;
            resizeNurseries(blocks);
        }
    }
}
