#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

include!(env!("GC_MARK_NONMOVING_LAYOUT_RS"));

unsafe extern "C" {
    fn markQueuePushClosureGC(queue: *mut u8, closure: *mut u8);
}

/// Push a nonmoving root found during young-generation evacuation.
///
/// # Safety
///
/// `gct` is the GC thread that owns the capability's update queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_mark_nonmoving(gct: *mut u8, closure: *mut u8) {
    unsafe {
        let cap = gct.add(GCT_CAP).cast::<*mut u8>().read();
        markQueuePushClosureGC(cap.add(CAP_UPD_REM_SET), closure);
    }
}
