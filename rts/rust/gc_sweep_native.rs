#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;

include!(env!("GC_SWEEP_LAYOUT_RS"));

unsafe extern "C" {
    fn freeGroup(descriptor: *mut c_void);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

// Note [Native mark-sweep blocks]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A zero bitmap releases a marked block. A sparse nonzero bitmap marks a
// retained block as fragmented. Copied blocks without BF_MARKED stay in the
// old-block list for generation finalization.

/// Sweep the marked old blocks of one generation.
///
/// # Safety
///
/// The collector owns `generation` and its mark bitmaps.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sweep(generation: *mut u8) {
    unsafe {
        let word_bits = usize::BITS as usize;
        let bitmap_words = BLOCK_WORDS / word_bits;
        let fragment_threshold = BLOCK_WORDS * 3 / (word_bits * 4);
        let mut live = 0usize;
        let mut previous = ptr::null_mut::<u8>();
        let mut block = read::<*mut u8>(generation, GEN_OLD_BLOCKS);
        while !block.is_null() {
            let next = read::<*mut u8>(block, BDESC_LINK);
            let flags = read::<u16>(block, BDESC_FLAGS);
            if flags as usize & BF_MARKED_VALUE == 0 {
                previous = block;
                block = next;
                continue;
            }
            let bitmap = read::<*mut usize>(block, BDESC_BITMAP);
            let mut occupied_words = 0usize;
            for index in 0..bitmap_words {
                occupied_words += (bitmap.add(index).read() != 0) as usize;
            }
            live = live.wrapping_add(occupied_words * word_bits);
            if occupied_words == 0 {
                let count = read::<usize>(generation, GEN_N_OLD_BLOCKS);
                write(generation, GEN_N_OLD_BLOCKS, count.wrapping_sub(1));
                if previous.is_null() {
                    write(generation, GEN_OLD_BLOCKS, next);
                } else {
                    write(previous, BDESC_LINK, next);
                }
                freeGroup(block.cast());
            } else {
                let mut new_flags = flags | BF_SWEPT_VALUE as u16;
                if occupied_words < fragment_threshold {
                    new_flags |= BF_FRAGMENTED_VALUE as u16;
                }
                write(block, BDESC_FLAGS, new_flags);
                previous = block;
            }
            block = next;
        }
        write(generation, GEN_LIVE_ESTIMATE, live);
    }
}
