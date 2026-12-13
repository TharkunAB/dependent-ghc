#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("GC_RESIZE_GENERATIONS_LAYOUT_RS"));

unsafe extern "C" {
    static mut RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static n_capabilities: u32;
    static mut heap_overflow: bool;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

// Note [Native generation size limit]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A major GC estimates the oldest live size and sets the next collection
// limits. A finite maximum heap can reduce those limits. Report overflow if
// the live heap already exceeds the available space.

/// Resize the collection limits after a moving major GC.
///
/// # Safety
///
/// The collector owns generation metadata and RTS flags.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_resize_generations() {
    unsafe {
        let flags = ptr::addr_of_mut!(RtsFlags);
        let count = read::<u32>(flags, FLAGS_GENERATIONS) as usize;
        if count <= 1 {
            return;
        }
        let oldest = oldest_gen;
        let max = read::<u32>(flags, FLAGS_MAX_HEAP) as usize;
        let estimate = read::<usize>(oldest, GEN_LIVE_ESTIMATE);
        let words = if estimate != 0 {
            estimate
        } else {
            read::<usize>(oldest, GEN_N_WORDS)
        };
        let live = words.div_ceil(BLOCK_WORDS)
            + read::<usize>(oldest, GEN_N_LARGE_BLOCKS)
            + read::<usize>(oldest, GEN_N_COMPACT_BLOCKS);
        let factor = read::<f64>(flags, FLAGS_OLD_FACTOR);
        let mut size = ((live as f64) * factor) as usize;
        size = size.max(read::<u32>(flags, FLAGS_MIN_OLD) as usize);
        if read::<bool>(flags, FLAGS_HEAP_SUGGESTION_AUTO) {
            let suggested = if max > 0 { size.min(max) } else { size };
            write(
                flags,
                FLAGS_HEAP_SUGGESTION,
                suggested.min(u32::MAX as usize) as u32,
            );
        }
        let pc_free = read::<f64>(flags, FLAGS_PC_FREE);
        let capability_count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        let min_alloc = (((pc_free * max as f64) / 200.0) as usize)
            .max((read::<u32>(flags, FLAGS_MIN_ALLOC) as usize).saturating_mul(capability_count));
        let nonmoving = read::<bool>(flags, FLAGS_NONMOVING);
        let threshold = read::<f64>(flags, FLAGS_COMPACT_THRESHOLD);
        let compact = !nonmoving
            && (read::<bool>(flags, FLAGS_COMPACT)
                || (max > 0
                    && (read::<usize>(oldest, GEN_N_BLOCKS) as f64)
                        > (threshold * max as f64) / 100.0));
        write(
            oldest,
            GEN_MARK,
            (compact || read::<bool>(flags, FLAGS_SWEEP)) as i32,
        );
        write(oldest, GEN_COMPACT, compact as i32);
        if max != 0 {
            if max < min_alloc {
                heap_overflow = true;
                return;
            }
            let divisor = if compact || nonmoving {
                (count - 1) * 2 - 1
            } else {
                (count - 1) * 2
            };
            if divisor == 0 {
                heap_overflow = true;
                return;
            }
            let required = if compact || nonmoving {
                size.saturating_add(size.saturating_sub(1).saturating_mul(divisor - 1))
                    .saturating_add(min_alloc)
            } else {
                size.saturating_mul(divisor).saturating_add(min_alloc)
            };
            if required > max {
                size = (max - min_alloc) / divisor;
            }
            if size < live {
                heap_overflow = true;
                return;
            }
        }
        for index in 0..count {
            write(generations.add(index * GEN_BYTES), GEN_MAX_BLOCKS, size);
        }
    }
}
