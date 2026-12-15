#![no_std]

use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_NEED_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn flags<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

/// Estimate required blocks and select the next collection generation.
///
/// # Safety
///
/// The storage manager must have initialized all generation records.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn calcNeeded(force_major: bool, blocks_needed: *mut usize) -> usize {
    unsafe {
        let count = flags::<u32>(FLAGS_GENERATIONS) as usize;
        let mut selected = if force_major {
            (count as u32).wrapping_sub(1) as usize
        } else {
            0
        };
        let mut needed = 0usize;
        for index in 0..count {
            let generation = generations.add(index * GEN_BYTES);
            let live = read::<usize>(generation, GEN_LIVE_ESTIMATE);
            let n_blocks = read::<usize>(generation, GEN_N_BLOCKS);
            let mut blocks = if live != 0 {
                live / BLOCK_WORDS
            } else {
                n_blocks
            };
            blocks = blocks
                .wrapping_add(
                    AtomicUsize::from_ptr(generation.add(GEN_N_LARGE_BLOCKS).cast())
                        .load(Ordering::Relaxed),
                )
                .wrapping_add(
                    AtomicUsize::from_ptr(generation.add(GEN_N_COMPACT_BLOCKS).cast())
                        .load(Ordering::Relaxed),
                );
            needed = needed.wrapping_add(blocks);
            if index == 0 || blocks > read::<usize>(generation, GEN_MAX_BLOCKS) {
                selected = selected.max(index);
                if read::<i32>(generation, GEN_MARK) != 0 {
                    needed = needed
                        .wrapping_add(n_blocks / (usize::BITS as usize))
                        .wrapping_add(n_blocks / 100);
                }
                if read::<i32>(generation, GEN_COMPACT) == 0
                    && !(flags::<bool>(FLAGS_NONMOVING) && generation == oldest_gen)
                {
                    needed = needed.wrapping_add(n_blocks);
                }
            }
        }
        if !blocks_needed.is_null() {
            blocks_needed.write(needed);
        }
        selected
    }
}
