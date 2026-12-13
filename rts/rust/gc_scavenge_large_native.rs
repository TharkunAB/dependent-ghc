#![no_std]
#![cfg(not(ghc_rts_profiling))]

#[cfg(ghc_rts_threaded)]
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_LARGE_LAYOUT_RS"));

unsafe extern "C" {
    #[cfg(ghc_rts_threaded)]
    fn yieldThread();
    fn ghc_rust_gc_scavenge_one(gct: *mut u8, closure: *mut usize, scan_srt: bool) -> bool;
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
    fn closure_sizeW_(closure: *const u8, info: *const u8) -> u32;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[cfg(ghc_rts_threaded)]
unsafe fn lock(generation: *mut u8) {
    unsafe {
        let word = AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast());
        loop {
            if word
                .compare_exchange(1, 0, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                return;
            }
            for _ in 0..1000 {
                spin_loop();
            }
            yieldThread();
        }
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn unlock(generation: *mut u8) {
    unsafe {
        AtomicUsize::from_ptr(generation.add(GEN_SYNC + SPIN_LOCK).cast())
            .store(1, Ordering::Release);
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn lock(_generation: *mut u8) {}

#[cfg(not(ghc_rts_threaded))]
unsafe fn unlock(_generation: *mut u8) {}

unsafe fn prepend_double(block: *mut u8, head: *mut *mut u8) {
    unsafe {
        let old = head.read();
        write(block, BDESC_LINK, old);
        write(block, BDESC_BACK, ptr::null_mut::<u8>());
        if !old.is_null() {
            write(old, BDESC_BACK, block);
        }
        head.write(block);
    }
}

// Note [Native large-object work list]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Move a descriptor to a generation's scanned list before scanning it.
// Evacuation can add new descriptors to the workspace work list during the
// scan, so read that head again after each object.

/// Drain and scan a generation's large-object work list.
///
/// # Safety
///
/// `gct` owns `workspace`; its large-object descriptors are valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_large(gct: *mut u8, workspace: *mut u8) {
    unsafe {
        let generation = read::<*mut u8>(workspace, WS_GEN);
        let generation_no = read::<u32>(generation, GEN_NO);
        write(gct, GCT_EVAC_GEN, generation_no);
        loop {
            let block = read::<*mut u8>(workspace, WS_TODO_LARGE);
            if block.is_null() {
                break;
            }
            let next = read::<*mut u8>(block, BDESC_LINK);
            write(workspace, WS_TODO_LARGE, next);
            lock(generation);
            let compact = read::<u16>(block, BDESC_FLAGS) as usize & BF_COMPACT_VALUE != 0;
            let closure = if compact {
                prepend_double(block, generation.add(GEN_LIVE_COMPACT).cast());
                let start = read::<*mut u8>(block, BDESC_START);
                let owner = read::<*mut u8>(start, COMPACT_BLOCK_OWNER);
                let total = read::<usize>(owner, COMPACT_TOTAL_W);
                let count = read::<usize>(generation, GEN_N_LIVE_COMPACT);
                write(
                    generation,
                    GEN_N_LIVE_COMPACT,
                    count.wrapping_add(total / BLOCK_SIZE_WORDS),
                );
                owner
            } else {
                prepend_double(block, generation.add(GEN_SCAVENGED_LARGE).cast());
                let count = read::<usize>(generation, GEN_N_SCAVENGED_LARGE);
                write(
                    generation,
                    GEN_N_SCAVENGED_LARGE,
                    count.wrapping_add(read::<u32>(block, BDESC_BLOCKS) as usize),
                );
                read::<*mut u8>(block, BDESC_START)
            };
            unlock(generation);
            if ghc_rust_gc_scavenge_one(gct, closure.cast(), false) && generation_no > 0 {
                ghc_rust_gc_record_mutable(gct, closure, generation_no);
            }
            let entry = ptr::with_exposed_provenance::<u8>(
                AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire),
            );
            let info = entry.sub(INFO_TABLE_BYTES);
            let size = closure_sizeW_(closure, info) as usize;
            let scanned = read::<usize>(gct, GCT_SCANNED);
            write(gct, GCT_SCANNED, scanned.wrapping_add(size));
        }
    }
}
