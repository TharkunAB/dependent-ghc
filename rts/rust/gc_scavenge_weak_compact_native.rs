#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_WEAK_COMPACT_LAYOUT_RS"));

unsafe extern "C" {
    static stg_COMPACT_NFDATA_CLEAN_info: u8;
    static stg_COMPACT_NFDATA_DIRTY_info: u8;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn allocHashTable() -> *mut c_void;
    fn mapHashTable(
        table: *mut c_void,
        context: *mut c_void,
        visit: unsafe extern "C" fn(*mut c_void, usize, *const c_void),
    );
    fn insertHashTable(table: *mut c_void, key: usize, value: *const c_void);
    fn freeHashTable(table: *mut c_void, free: *const c_void);
}

#[repr(C)]
struct Rehash {
    gct: *mut u8,
    target: *mut c_void,
}

unsafe extern "C" fn evacuate_hash_key(context: *mut c_void, key: usize, value: *const c_void) {
    unsafe {
        let data = &mut *context.cast::<Rehash>();
        let mut closure = ptr::with_exposed_provenance_mut::<u8>(key);
        ghc_rust_gc_evacuate_root(data.gct, &raw mut closure);
        insertHashTable(data.target, closure.addr(), value);
    }
}

// Note [Native live weak and compact hash roots]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A live WEAK follows value, key, and both finalizer roots. A compact hash
// stores closure addresses as keys. Rebuild the table after evacuation so
// lookup uses the copied addresses.

/// Scan the strong roots of a known live weak pointer.
///
/// # Safety
///
/// `closure` is a valid live StgWeak owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_live_weak(gct: *mut u8, closure: *mut u8) {
    unsafe {
        for offset in [WEAK_VALUE, WEAK_KEY, WEAK_FINALIZER, WEAK_CFINALIZERS] {
            ghc_rust_gc_evacuate_root(gct, closure.add(offset).cast());
        }
    }
}

/// Rehash a compact region's sharing table after its keys move.
///
/// # Safety
///
/// `closure` is a valid StgCompactNFData owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_compact(gct: *mut u8, closure: *mut u8) {
    unsafe {
        let saved_eager = gct.add(GCT_EAGER_PROMOTION).cast::<bool>().read();
        gct.add(GCT_EAGER_PROMOTION).cast::<bool>().write(false);
        let hash_slot = closure.add(COMPACT_HASH).cast::<*mut c_void>();
        let old = hash_slot.read();
        if !old.is_null() {
            let new = allocHashTable();
            let mut context = Rehash { gct, target: new };
            mapHashTable(old, (&raw mut context).cast(), evacuate_hash_key);
            freeHashTable(old, ptr::null());
            hash_slot.write(new);
        }
        gct.add(GCT_EAGER_PROMOTION)
            .cast::<bool>()
            .write(saved_eager);
        let failed = gct.add(GCT_FAILED_TO_EVAC).cast::<bool>().read();
        let info = if failed {
            ptr::addr_of!(stg_COMPACT_NFDATA_DIRTY_info).addr()
        } else {
            ptr::addr_of!(stg_COMPACT_NFDATA_CLEAN_info).addr()
        };
        AtomicUsize::from_ptr(closure.cast()).store(info, Ordering::Release);
    }
}
