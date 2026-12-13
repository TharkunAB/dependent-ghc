#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

include!(env!("GC_FINISH_STATS_LAYOUT_RS"));

unsafe extern "C" {
    static ghc_rust_gc_live_words: usize;
    static ghc_rust_gc_live_blocks: usize;
    static ghc_rust_gc_copied_words: usize;
    static N: u32;
    fn stat_endGCWorker(cap: *mut u8, gct: *mut u8);
    fn stat_endGC(
        cap: *mut u8,
        gct: *mut u8,
        live: usize,
        copied: usize,
        slop: usize,
        generation: u32,
        active_threads: u32,
        parallel_max_copied: usize,
        parallel_balanced_copied: usize,
        any_work: usize,
        scav_find_work: usize,
        max_todo_overflow: usize,
    );
}

// Note [Native sequential GC statistics]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The sequential collector has one active GC thread. The generation phase
// records the live, copied, and block totals before this adapter reports them.

/// Report one sequential collection to the RTS statistics provider.
///
/// # Safety
///
/// `cap` and `gct` are the initiating capability and GC thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_finish_stats(cap: *mut u8, gct: *mut u8) {
    unsafe {
        let live = ghc_rust_gc_live_words;
        let copied = ghc_rust_gc_copied_words;
        let total_words = ghc_rust_gc_live_blocks.wrapping_mul(BLOCK_WORDS);
        let slop = total_words.wrapping_sub(live);
        stat_endGCWorker(cap, gct);
        stat_endGC(
            cap,
            gct,
            live,
            copied,
            slop,
            N,
            1,
            0,
            0,
            gct.add(GCT_ANY_WORK).cast::<usize>().read(),
            gct.add(GCT_SCAV_FIND_WORK).cast::<usize>().read(),
            gct.add(GCT_MAX_TODO_OVERFLOW).cast::<usize>().read(),
        );
    }
}
