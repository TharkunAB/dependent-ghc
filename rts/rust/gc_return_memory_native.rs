#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ptr;

include!(env!("GC_RETURN_MEMORY_LAYOUT_RS"));

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GcConfig {
    collect_gen: u32,
    do_heap_census: bool,
    overflow_gc: bool,
    deadlock_detect: bool,
    nonconcurrent: bool,
    parallel: bool,
}
const _: [(); GC_CONFIG_SIZE] = [(); core::mem::size_of::<GcConfig>()];

static mut CONSEC_IDLE_GCS: u32 = 0;

unsafe extern "C" {
    static RtsFlags: u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static mut nurseries: *mut u8;
    static n_nurseries: u32;
    static mut exec_block: *mut u8;
    static mblocks_allocated: usize;
    static mut heap_overflow: bool;
    fn countAllocdBlocks(descriptor: *mut u8) -> usize;
    fn arenaBlocks() -> usize;
    fn returnMemoryToOS(megablocks: u32) -> u32;
    fn pow(base: f64, exponent: f64) -> f64;
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_nonmoving_live_words(copied: *mut usize, uncopied: *mut usize);
    fn ghc_rust_gc_trace_mem_return(cap: *mut u8, got: u32, needed: u32, returned: u32);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn blocks_to_mblocks(blocks: usize) -> usize {
    if blocks <= BLOCKS_PER_MBLOCK_VALUE {
        1
    } else {
        1 + (blocks - BLOCKS_PER_MBLOCK_VALUE)
            .saturating_mul(BLOCK_BYTES)
            .div_ceil(MBLOCK_BYTES)
    }
}

// Note [Native major-GC memory return]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Retain space for live copied objects, uncopied objects, nurseries, and
// allocator overhead. The retained target decays across idle major GCs.
// The block allocator decides which complete megablocks it can release.

/// Return unused megablocks after a major collection.
///
/// # Safety
///
/// The collector owns generation metadata and the block allocator lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_return_memory(config: GcConfig, cap: *mut u8, _gct: *mut u8) {
    unsafe {
        let flags = ptr::addr_of!(RtsFlags);
        let count = read::<u32>(flags, FLAGS_GENERATIONS) as usize;
        let nonmoving = read::<bool>(flags, FLAGS_NONMOVING);
        let mut copied_words = 0usize;
        let mut uncopied_words = 0usize;
        for index in 0..count {
            let generation = generations.add(index * GEN_BYTES);
            let estimate = read::<usize>(generation, GEN_LIVE_ESTIMATE);
            let live = if estimate != 0 {
                estimate
            } else {
                read::<usize>(generation, GEN_N_WORDS)
            };
            if !(nonmoving && generation == oldest_gen) {
                copied_words = copied_words.wrapping_add(live);
            }
            uncopied_words = uncopied_words
                .wrapping_add(read::<usize>(generation, GEN_N_LARGE_WORDS))
                .wrapping_add(read::<usize>(generation, GEN_N_COMPACT_BLOCKS) * BLOCK_WORDS);
        }
        #[cfg(ghc_rts_threaded)]
        if nonmoving {
            ghc_rust_gc_nonmoving_live_words(&raw mut copied_words, &raw mut uncopied_words);
        }
        let mut copied_live = copied_words.div_ceil(BLOCK_WORDS);
        let mut uncopied_live = uncopied_words.div_ceil(BLOCK_WORDS);
        let min_old = read::<u32>(flags, FLAGS_MIN_OLD) as usize;
        let extra = min_old.saturating_sub(copied_live.saturating_add(uncopied_live));
        if read::<i32>(oldest_gen, GEN_COMPACT) != 0 || nonmoving {
            uncopied_live = uncopied_live.wrapping_add(extra);
        } else {
            copied_live = copied_live.wrapping_add(extra);
        }

        let mut prealloc = 0usize;
        for index in 0..n_nurseries as usize {
            prealloc = prealloc.wrapping_add(read::<usize>(
                nurseries.add(index * NURSERY_BYTES),
                NURSERY_N_BLOCKS,
            ));
        }
        prealloc = prealloc
            .wrapping_add(read::<u32>(flags, FLAGS_LARGE_ALLOC_LIM) as usize)
            .wrapping_add(countAllocdBlocks(exec_block))
            .wrapping_add(arenaBlocks());
        CONSEC_IDLE_GCS = if config.overflow_gc {
            0
        } else {
            CONSEC_IDLE_GCS.saturating_add(1)
        };
        let old_factor = read::<f64>(flags, FLAGS_OLD_FACTOR);
        let decay = read::<f64>(flags, FLAGS_RETURN_DECAY);
        let scaled_factor = if decay > 0.0 {
            old_factor / pow(2.0, (CONSEC_IDLE_GCS as f32 as f64) / decay)
        } else {
            old_factor
        };
        let copied_factor = if read::<i32>(oldest_gen, GEN_COMPACT) != 0 {
            1.2
        } else {
            2.0
        };
        let scaled_needed = ((scaled_factor + copied_factor) * copied_live as f64
            + (scaled_factor + 1.2) * uncopied_live as f64) as usize;
        let mut needed = prealloc.wrapping_add(scaled_needed);
        needed = needed.max(read::<u32>(flags, FLAGS_HEAP_SUGGESTION) as usize);
        let max = read::<u32>(flags, FLAGS_MAX_HEAP) as usize;
        if max != 0 {
            needed = needed.min(max);
        }
        let needed_mblocks = blocks_to_mblocks(needed);
        let got = mblocks_allocated;
        let returned = if got > needed_mblocks {
            returnMemoryToOS((got - needed_mblocks).min(u32::MAX as usize) as u32) as usize
        } else {
            0
        };
        ghc_rust_gc_trace_mem_return(
            cap,
            got.min(u32::MAX as usize) as u32,
            needed_mblocks.min(u32::MAX as usize) as u32,
            returned as u32,
        );
        if max != 0 && got.saturating_sub(returned) > blocks_to_mblocks(max) {
            heap_overflow = true;
        }
    }
}
