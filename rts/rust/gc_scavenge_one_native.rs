#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_ONE_LAYOUT_RS"));

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    static mut mark_stack_bd: *mut u8;
    static mut mark_sp: *mut usize;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_srt(gct: *mut u8, info: *mut u8, thunk: bool);
    fn ghc_rust_gc_scavenge_complex(
        gct: *mut u8,
        block: *mut u8,
        closure: *mut usize,
        info: *mut u8,
        closure_type: u32,
    ) -> *mut usize;
    fn ghc_rust_gc_scavenge_live_weak(gct: *mut u8, closure: *mut u8);
    fn ghc_rust_gc_scavenge_compact(gct: *mut u8, closure: *mut u8);
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn scan_payload(gct: *mut u8, closure: *mut usize, info: *mut u8, thunk: bool) {
    unsafe {
        let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
        let header = if thunk { THUNK_WORDS } else { HEADER_WORDS };
        let payload = closure.add(header).cast::<*mut u8>();
        for index in 0..pointers {
            ghc_rust_gc_evacuate_root(gct, payload.add(index));
        }
    }
}

// Note [Native one-object scan]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Mark-stack objects need SRT roots. A mutable-list or large-list object does
// not need SRT traversal here. Both paths use the same closure field scan.

/// Scan one heap object and report whether promotion failed.
///
/// # Safety
///
/// `closure` is a valid object owned by the stopped collector.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_one(
    gct: *mut u8,
    closure: *mut usize,
    scan_srt: bool,
) -> bool {
    unsafe {
        let mut info;
        let mut kind;
        loop {
            info = ptr::with_exposed_provenance_mut::<u8>(
                AtomicUsize::from_ptr(closure).load(Ordering::Acquire),
            );
            kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
            if kind != TYPE_WHITEHOLE {
                break;
            }
            spin_loop();
        }
        match kind {
            TYPE_FUN | TYPE_FUN_0_1 | TYPE_FUN_1_0 | TYPE_FUN_1_1 | TYPE_FUN_2_0 | TYPE_FUN_0_2 => {
                if scan_srt {
                    ghc_rust_gc_scavenge_srt(gct, info, false);
                }
                scan_payload(gct, closure, info, false);
            }
            TYPE_THUNK | TYPE_THUNK_0_1 | TYPE_THUNK_1_0 | TYPE_THUNK_1_1 | TYPE_THUNK_2_0
            | TYPE_THUNK_0_2 => {
                if scan_srt {
                    ghc_rust_gc_scavenge_srt(gct, info, true);
                }
                scan_payload(gct, closure, info, true);
            }
            TYPE_CONSTR | TYPE_CONSTR_NOCAF | TYPE_CONSTR_0_1 | TYPE_CONSTR_1_0
            | TYPE_CONSTR_1_1 | TYPE_CONSTR_2_0 | TYPE_CONSTR_0_2 | TYPE_PRIM => {
                scan_payload(gct, closure, info, false);
            }
            TYPE_WEAK if !scan_srt => ghc_rust_gc_scavenge_live_weak(gct, closure.cast()),
            TYPE_WEAK => scan_payload(gct, closure, info, false),
            TYPE_IND | TYPE_IND_STATIC | TYPE_BLACKHOLE => {
                ghc_rust_gc_evacuate_root(gct, closure.cast::<u8>().add(IND_INDIRECTEE).cast());
            }
            TYPE_COMPACT_NFDATA => ghc_rust_gc_scavenge_compact(gct, closure.cast()),
            _ => {
                ghc_rust_gc_scavenge_complex(gct, ptr::null_mut(), closure, info, kind as u32);
            }
        }
        let failed = read::<bool>(gct, GCT_FAILED_TO_EVAC);
        write(gct, GCT_FAILED_TO_EVAC, false);
        failed
    }
}

/// Drain the mark stack and record objects that still point to younger generations.
///
/// # Safety
///
/// `gct` owns the mark stack for this sequential collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_mark_stack(gct: *mut u8) {
    unsafe {
        let generation = read::<u32>(oldest_gen, GEN_NO);
        write(gct, GCT_EVAC_GEN, generation);
        loop {
            let block = mark_stack_bd;
            if block.is_null() {
                break;
            }
            if mark_sp.addr() & BLOCK_MASK_VALUE == 0 {
                let previous = read::<*mut u8>(block, BDESC_LINK);
                if previous.is_null() {
                    break;
                }
                mark_stack_bd = previous;
                mark_sp = read::<*mut usize>(previous, BDESC_START).add(BLOCK_SIZE_WORDS);
            }
            mark_sp = mark_sp.sub(1);
            let closure = ptr::with_exposed_provenance_mut::<usize>(mark_sp.read());
            if ghc_rust_gc_scavenge_one(gct, closure, true) && generation > 0 {
                ghc_rust_gc_record_mutable(gct, closure.cast(), generation);
            }
        }
    }
}
