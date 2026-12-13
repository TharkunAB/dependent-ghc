#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("GC_SCAVENGE_TSO_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
}

#[inline]
unsafe fn root(gct: *mut u8, tso: *mut u8, offset: usize) {
    unsafe { ghc_rust_gc_evacuate_root(gct, tso.add(offset).cast()) }
}

// Note [Native TSO root scan]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The why_blocked field publishes block_info. Read it with acquire order
// before following block_info as a closure. Bound InCalls also hold a TSO root.

/// Scan the closure roots held by a copied TSO.
///
/// # Safety
///
/// `tso` is a valid copied TSO owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_tso(gct: *mut u8, tso: *mut usize) {
    unsafe {
        let bytes = tso.cast::<u8>();
        let bound = bytes.add(TSO_BOUND).cast::<*mut u8>().read();
        if !bound.is_null() {
            ghc_rust_gc_evacuate_root(gct, bound.add(INCALL_TSO).cast());
        }
        let saved_eager = gct.add(GCT_EAGER_PROMOTION).cast::<bool>().read();
        gct.add(GCT_EAGER_PROMOTION).cast::<bool>().write(false);
        for offset in [
            TSO_BLOCKED_EXCEPTIONS,
            TSO_BQ,
            TSO_TREC,
            TSO_STACKOBJ,
            TSO_LINK,
        ] {
            root(gct, bytes, offset);
        }
        if !bytes.add(TSO_LABEL).cast::<*mut u8>().read().is_null() {
            root(gct, bytes, TSO_LABEL);
        }
        let why = AtomicU32::from_ptr(bytes.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire);
        if (why as usize) & BLOCK_INFO_CLOSURE_MASK == 0 {
            root(gct, bytes, TSO_BLOCK_INFO);
        }
        let failed = gct.add(GCT_FAILED_TO_EVAC).cast::<bool>().read();
        bytes.add(TSO_DIRTY).cast::<u32>().write(failed as u32);
        gct.add(GCT_EAGER_PROMOTION)
            .cast::<bool>()
            .write(saved_eager);
    }
}
