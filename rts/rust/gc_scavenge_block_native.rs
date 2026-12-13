#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_BLOCK_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_srt(gct: *mut u8, info: *mut u8, thunk: bool);
    fn ghc_rust_gc_scavenge_complex(
        gct: *mut u8,
        block: *mut u8,
        closure: *mut usize,
        info: *mut u8,
        closure_type: u32,
    ) -> *mut usize;
    fn ghc_rust_gc_record_mutable(gct: *mut u8, closure: *mut u8, generation: u32);
    fn push_scanned_block(block: *mut u8, workspace: *mut u8);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn advance_words(start: *mut usize, words: usize) -> *mut usize {
    let bytes = words
        .checked_mul(core::mem::size_of::<usize>())
        .unwrap_or_else(|| unsafe { barf(c"native GC: closure size overflow".as_ptr()) });
    let address = start
        .addr()
        .checked_add(bytes)
        .unwrap_or_else(|| unsafe { barf(c"native GC: closure address overflow".as_ptr()) });
    ptr::with_exposed_provenance_mut(address)
}

unsafe fn scan_payload(
    gct: *mut u8,
    closure: *mut usize,
    info: *mut u8,
    thunk: bool,
) -> *mut usize {
    unsafe {
        let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
        let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
        let header = if thunk {
            THUNK_HEADER_WORDS
        } else {
            HEADER_WORDS
        };
        let payload = advance_words(closure, header);
        for index in 0..pointers {
            let slot = advance_words(payload, index).cast::<*mut u8>();
            ghc_rust_gc_evacuate_root(gct, slot);
        }
        let payload_words = pointers
            .checked_add(nonpointers)
            .unwrap_or_else(|| barf(c"native GC: payload size overflow".as_ptr()));
        advance_words(payload, payload_words)
    }
}

// Note [Native block scanning]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// An ordinary closure records its pointer count in its info table. Scan
// those slots and then advance over its nonpointer words. Complex mutable
// and stack closures require a type-specific scanner before this entry links.

/// Scan copied closures in one GC block.
///
/// # Safety
///
/// `gct` owns `block`; its scan and free pointers delimit valid closures.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_block(gct: *mut u8, block: *mut u8) {
    unsafe {
        write(gct, GCT_SCAN_BD, block);
        let generation = read::<u16>(block, BDESC_GEN_NO) as u32;
        let generation_count = ptr::addr_of!(RtsFlags)
            .add(FLAGS_GENERATIONS)
            .cast::<u32>()
            .read();
        if generation >= generation_count {
            barf(c"native GC: invalid scavenge generation".as_ptr());
        }
        write(gct, GCT_EVAC_GEN, generation);
        let saved_eager = read::<bool>(gct, GCT_EAGER_PROMOTION);
        write(gct, GCT_FAILED_TO_EVAC, false);
        let workspace_offset = (generation as usize)
            .checked_mul(WORKSPACE_BYTES)
            .and_then(|n| n.checked_add(GCT_GENS))
            .unwrap_or_else(|| barf(c"native GC: workspace offset overflow".as_ptr()));
        let workspace = gct.wrapping_add(workspace_offset);
        let mut current = read::<*mut usize>(block, BDESC_SCAN);
        loop {
            let free = read::<*mut usize>(block, BDESC_FREE);
            let todo_free = read::<*mut usize>(workspace, WS_TODO_FREE);
            let is_todo = read::<*mut u8>(workspace, WS_TODO_BD) == block;
            if current >= free && !(is_todo && current < todo_free) {
                break;
            }
            let closure = current;
            let info_word = AtomicUsize::from_ptr(closure).load(Ordering::Acquire);
            if info_word & 1 != 0 {
                barf(c"native GC: forwarding pointer in to-space".as_ptr());
            }
            let info = ptr::with_exposed_provenance_mut::<u8>(info_word);
            let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
            current = match kind {
                TYPE_FUN | TYPE_FUN_0_1 | TYPE_FUN_1_0 | TYPE_FUN_1_1 | TYPE_FUN_2_0
                | TYPE_FUN_0_2 => {
                    ghc_rust_gc_scavenge_srt(gct, info, false);
                    scan_payload(gct, closure, info, false)
                }
                TYPE_THUNK | TYPE_THUNK_0_1 | TYPE_THUNK_1_0 | TYPE_THUNK_1_1 | TYPE_THUNK_2_0
                | TYPE_THUNK_0_2 => {
                    ghc_rust_gc_scavenge_srt(gct, info, true);
                    scan_payload(gct, closure, info, true)
                }
                TYPE_CONSTR | TYPE_CONSTR_NOCAF | TYPE_CONSTR_0_1 | TYPE_CONSTR_1_0
                | TYPE_CONSTR_1_1 | TYPE_CONSTR_2_0 | TYPE_CONSTR_0_2 | TYPE_WEAK | TYPE_PRIM => {
                    scan_payload(gct, closure, info, false)
                }
                TYPE_BLACKHOLE => {
                    ghc_rust_gc_evacuate_root(
                        gct,
                        closure.cast::<u8>().wrapping_add(IND_INDIRECTEE).cast(),
                    );
                    advance_words(closure, IND_WORDS)
                }
                _ => ghc_rust_gc_scavenge_complex(gct, block, closure, info, kind as u32),
            };
            if current <= closure {
                barf(c"native GC: scanner did not advance".as_ptr());
            }
            if read::<bool>(gct, GCT_FAILED_TO_EVAC) {
                write(gct, GCT_FAILED_TO_EVAC, false);
                if generation > 0 {
                    ghc_rust_gc_record_mutable(gct, closure.cast(), generation);
                }
            }
        }
        let old_free = read::<*mut usize>(block, BDESC_FREE);
        if current > old_free {
            let todo_free = read::<*mut usize>(workspace, WS_TODO_FREE);
            let copied_bytes = todo_free
                .addr()
                .checked_sub(old_free.addr())
                .unwrap_or_else(|| barf(c"native GC: invalid to-do free pointer".as_ptr()));
            let copied = copied_bytes / core::mem::size_of::<usize>();
            let old = read::<usize>(gct, GCT_COPIED);
            write(gct, GCT_COPIED, old.wrapping_add(copied));
            write(block, BDESC_FREE, current);
        }
        let previous_scan = read::<*mut usize>(block, BDESC_SCAN);
        let free = read::<*mut usize>(block, BDESC_FREE);
        let scanned =
            free.addr().wrapping_sub(previous_scan.addr()) / core::mem::size_of::<usize>();
        let old = read::<usize>(gct, GCT_SCANNED);
        write(gct, GCT_SCANNED, old.wrapping_add(scanned));
        write(block, BDESC_SCAN, free);
        if read::<*mut u8>(workspace, WS_TODO_BD) != block {
            push_scanned_block(block, workspace);
        }
        write(gct, GCT_EAGER_PROMOTION, saved_eager);
        write(gct, GCT_SCAN_BD, ptr::null_mut::<u8>());
    }
}
