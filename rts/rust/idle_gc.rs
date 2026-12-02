use core::sync::atomic::{AtomicUsize, Ordering};

// Note [Idle GC activity state]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The ticker and scheduler share this state. A transition uses a sequentially
// consistent exchange. An observation uses a relaxed load, as in C.
static RECENT_ACTIVITY: AtomicUsize = AtomicUsize::new(0);

core::arch::global_asm!(".hidden ghc_rust_idle_gc_swap");
core::arch::global_asm!(".hidden ghc_rust_idle_gc_load");

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_swap(value: usize) -> usize {
    RECENT_ACTIVITY.swap(value, Ordering::SeqCst)
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_idle_gc_load() -> usize {
    RECENT_ACTIVITY.load(Ordering::Relaxed)
}
