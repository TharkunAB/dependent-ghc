#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ptr;

unsafe extern "C" {
    static mut nonmoving_large_objects: *mut u8;
    static mut nonmoving_marked_large_objects: *mut u8;
    static mut n_nonmoving_large_blocks: usize;
    static mut n_nonmoving_marked_large_blocks: usize;
    fn ghc_rust_free_large_groups(head: *mut u8, max_groups: u32);
}

// Note [Large-object sweep ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The marker moves live descriptors to the marked list. Only dead descriptors
// remain on the old list. Free the old list before publishing the live list.

/// Sweep dead nonmoving large objects after the marker finishes.
///
/// # Safety
///
/// The caller owns the nonmoving collection's large-object lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingSweepLargeObjects() {
    unsafe {
        let dead = nonmoving_large_objects;
        ghc_rust_free_large_groups(dead, 10000);
        nonmoving_large_objects = nonmoving_marked_large_objects;
        n_nonmoving_large_blocks = n_nonmoving_marked_large_blocks;
        nonmoving_marked_large_objects = ptr::null_mut();
        n_nonmoving_marked_large_blocks = 0;
    }
}
