#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("NONMOVING_SCAVENGE_ONE_LAYOUT_RS"));

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    fn ghc_rust_gc_scavenge_one(gct: *mut u8, closure: *mut usize, scan_srt: bool) -> bool;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
    fn markQueuePushClosureGC(queue: *mut u8, closure: *mut u8);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

// Note [Scavenge a new nonmoving object]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The ordinary scanner follows the closure's fields and SRT. A weak pointer
// needs its key promoted before those fields. A failed promotion of a mutable
// cell must also add its current fields to the nonmoving mark queue.

/// Scan one closure evacuated into a nonmoving segment.
///
/// # Safety
///
/// `gct` owns `closure`, its capability, and the active GC work lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_nonmoving_scavenge_one(gct: *mut u8, closure: *mut usize) {
    unsafe {
        let bytes = closure.cast::<u8>();
        let info = AtomicPtr::from_ptr(bytes.cast::<*mut u8>()).load(Ordering::Acquire);
        let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
        if kind == TYPE_WEAK {
            let eager = read::<bool>(gct, GCT_EAGER);
            gct.add(GCT_EAGER).cast::<bool>().write(true);
            ghc_rust_gc_evacuate_root(gct, bytes.add(WEAK_KEY).cast());
            gct.add(GCT_EAGER).cast::<bool>().write(eager);
        }
        let failed = ghc_rust_gc_scavenge_one(gct, closure, true);
        if failed {
            let cap = read::<*mut u8>(gct, GCT_CAP);
            let queue = cap.add(CAP_UPD_REM_SET);
            let fields: &[usize] = match kind {
                TYPE_MVAR_CLEAN | TYPE_MVAR_DIRTY => &[MVAR_HEAD, MVAR_TAIL, MVAR_VALUE],
                TYPE_TVAR => &[TVAR_VALUE, TVAR_QUEUE],
                TYPE_MUT_VAR_CLEAN | TYPE_MUT_VAR_DIRTY => &[MUT_VAR_VALUE],
                _ => &[],
            };
            for &offset in fields {
                let slot = bytes.add(offset).cast::<*mut u8>();
                let pointer = AtomicPtr::from_ptr(slot).load(Ordering::Acquire);
                markQueuePushClosureGC(queue, pointer);
            }
            let generation = read::<u32>(oldest_gen, GEN_NO);
            if generation > 0 {
                ghc_rust_gc_record_mutable(gct, bytes, generation);
            }
        }
    }
}
