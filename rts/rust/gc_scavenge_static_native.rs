#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_STATIC_LAYOUT_RS"));

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    static static_flag: u32;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_scavenge_srt(gct: *mut u8, info: *mut u8, thunk: bool);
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

// Note [Native static list scan]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The low two bits tag each static list link. Keep that tag when moving the
// object to the scavenged list. New roots can append to the input list while
// this scan runs, so read the head again after each object.

/// Move and scan all static closures found by a major GC.
///
/// # Safety
///
/// `gct` owns the static object lists. `oldest_gen` names the target generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_static(gct: *mut u8) {
    unsafe {
        let oldest = oldest_gen;
        let generation = read::<u32>(oldest, GEN_NO);
        write(gct, GCT_EVAC_GEN, generation);
        loop {
            let flagged = read::<*mut u8>(gct, GCT_STATIC_OBJECTS);
            if flagged.addr() == static_flag as usize {
                break;
            }
            let closure =
                ptr::with_exposed_provenance_mut::<u8>(flagged.addr() & !STATIC_BITS_VALUE);
            let info = ptr::with_exposed_provenance_mut::<u8>(
                AtomicUsize::from_ptr(closure.cast()).load(Ordering::Acquire),
            );
            let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
            let link_words = match kind {
                TYPE_THUNK_STATIC | TYPE_IND_STATIC => HEADER_WORDS + 1,
                _ => {
                    let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
                    let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
                    HEADER_WORDS
                        .checked_add(pointers)
                        .and_then(|n| n.checked_add(nonpointers))
                        .unwrap_or_else(|| barf(c"native GC: static link offset overflow".as_ptr()))
                }
            };
            let link_bytes = link_words
                .checked_mul(core::mem::size_of::<usize>())
                .unwrap_or_else(|| barf(c"native GC: static link address overflow".as_ptr()));
            let link = closure.add(link_bytes).cast::<usize>();
            let next = AtomicUsize::from_ptr(link).load(Ordering::Relaxed);
            write(
                gct,
                GCT_STATIC_OBJECTS,
                ptr::with_exposed_provenance_mut::<u8>(next),
            );
            let scanned = read::<*mut u8>(gct, GCT_SCAVENGED_STATIC);
            AtomicUsize::from_ptr(link).store(scanned.addr(), Ordering::Relaxed);
            write(gct, GCT_SCAVENGED_STATIC, flagged);
            match kind {
                TYPE_IND_STATIC => {
                    ghc_rust_gc_evacuate_root(gct, closure.add(IND_INDIRECTEE).cast());
                    if read::<bool>(gct, GCT_FAILED_TO_EVAC) {
                        write(gct, GCT_FAILED_TO_EVAC, false);
                        ghc_rust_gc_record_mutable(gct, closure, generation);
                    }
                }
                TYPE_THUNK_STATIC => ghc_rust_gc_scavenge_srt(gct, info, true),
                TYPE_FUN_STATIC | TYPE_CONSTR | TYPE_CONSTR_NOCAF | TYPE_CONSTR_0_1
                | TYPE_CONSTR_1_0 | TYPE_CONSTR_1_1 | TYPE_CONSTR_2_0 | TYPE_CONSTR_0_2 => {
                    if kind == TYPE_FUN_STATIC {
                        ghc_rust_gc_scavenge_srt(gct, info, false);
                    }
                    let pointers = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
                    let payload = closure.add(HEADER_WORDS * core::mem::size_of::<usize>());
                    for index in 0..pointers {
                        ghc_rust_gc_evacuate_root(
                            gct,
                            payload.add(index * core::mem::size_of::<usize>()).cast(),
                        );
                    }
                }
                _ => barf(c"native GC: invalid static closure type".as_ptr()),
            }
        }
    }
}
