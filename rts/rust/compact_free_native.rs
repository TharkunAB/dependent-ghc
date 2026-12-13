#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;

include!(env!("COMPACT_FREE_LAYOUT_RS"));

unsafe extern "C" {
    fn freeGroup(descriptor: *mut c_void);
}

#[inline]
fn descriptor_for(block: *mut u8) -> *mut c_void {
    let address = block.addr();
    let descriptor = ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT)
        | (address & !MBLOCK_MASK_VALUE);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Native compact block release]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A compact owner follows the header in its first block. Read each block's
// next link before freeGroup releases that block's storage.

/// Release all blocks owned by a compact normal form.
///
/// # Safety
///
/// `owner` is a valid StgCompactNFData in a compact block group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactFree(owner: *mut u8) {
    unsafe {
        let mut block = owner.sub(COMPACT_BLOCK_BYTES);
        while !block.is_null() {
            let next = block.add(COMPACT_NEXT).cast::<*mut u8>().read();
            freeGroup(descriptor_for(block));
            block = next;
        }
    }
}
