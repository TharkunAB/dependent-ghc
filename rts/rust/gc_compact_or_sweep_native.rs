#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

include!(env!("GC_COMPACT_OR_SWEEP_LAYOUT_RS"));

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    fn sweep(generation: *mut u8);
}

// Note [Naive marked collection]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The mark bitmap identifies live objects in the oldest generation. Sweep
// keeps them in place and releases empty blocks. A physical compacting pass
// can replace this path after the Rust RTS can build the compiler.

/// Sweep the marked oldest generation.
///
/// # Safety
///
/// The collector owns `gct` and the oldest generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_compact_or_sweep(
    _gct: *mut u8,
    _dead: *mut *mut u8,
    _resurrected: *mut *mut u8,
) {
    unsafe { sweep(oldest_gen) }
}
