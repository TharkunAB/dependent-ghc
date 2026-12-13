#![no_std]

use core::ffi::c_void;

include!(env!("ALLOC_ARRAY_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_allocate_byte_array(
        cap: *mut c_void,
        bytes: usize,
        ccs: *mut c_void,
        header_bytes: usize,
        instrument: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize)>,
    ) -> *mut c_void;
    fn ghc_rust_allocate_pinned_byte_array(
        cap: *mut c_void,
        bytes: usize,
        alignment: usize,
        ccs: *mut c_void,
        header_bytes: usize,
        instrument: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize)>,
    ) -> *mut c_void;
    fn ghc_rust_allocate_mut_array(
        cap: *mut c_void,
        count: usize,
        init: *mut c_void,
        ccs: *mut c_void,
        header_bytes: usize,
        instrument: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize)>,
    ) -> *mut c_void;
    fn ghc_rust_allocate_small_mut_array(
        cap: *mut c_void,
        count: usize,
        init: *mut c_void,
        ccs: *mut c_void,
        header_bytes: usize,
        instrument: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, usize, usize)>,
    ) -> *mut c_void;
}

// Note [Native array allocation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// These entries use the Rust array constructors. The constructors request
// memory from the RTS heap allocator. The allocation remains in the nursery
// and follows the selected RTS way's header layout.

/// Return the number of card bytes for a pointer array.
#[unsafe(no_mangle)]
pub extern "C" fn mutArrPtrsCards(elems: usize) -> usize {
    let mask = (1usize << CARD_BITS) - 1;
    elems.wrapping_add(mask) >> CARD_BITS
}

/// Return the card table size in machine words.
#[unsafe(no_mangle)]
pub extern "C" fn mutArrPtrsCardTableSize(elems: usize) -> usize {
    mutArrPtrsCards(elems).wrapping_add(core::mem::size_of::<usize>() - 1)
        / core::mem::size_of::<usize>()
}

/// Allocate an ordinary pointer array in the RTS heap.
///
/// # Safety
///
/// `cap` must be a live capability. `init` and `ccs` must be valid when used.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateMutArrPtrs(
    cap: *mut c_void,
    count: usize,
    init: *mut c_void,
    ccs: *mut c_void,
) -> *mut c_void {
    unsafe { ghc_rust_allocate_mut_array(cap, count, init, ccs, MUT_ARRAY_HEADER, None) }
}

/// Allocate a small pointer array in the RTS heap.
///
/// # Safety
///
/// `cap` must be a live capability. `init` and `ccs` must be valid when used.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateSmallMutArrPtrs(
    cap: *mut c_void,
    count: usize,
    init: *mut c_void,
    ccs: *mut c_void,
) -> *mut c_void {
    unsafe {
        ghc_rust_allocate_small_mut_array(cap, count, init, ccs, SMALL_MUT_ARRAY_HEADER, None)
    }
}

/// Allocate a byte array in the RTS heap.
///
/// # Safety
///
/// `cap` must be a live capability. `ccs` must be valid when used.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateArrBytes(
    cap: *mut c_void,
    bytes: usize,
    ccs: *mut c_void,
) -> *mut c_void {
    unsafe { ghc_rust_allocate_byte_array(cap, bytes, ccs, ARRAY_BYTES_HEADER, None) }
}

/// Allocate a pinned byte array in the RTS heap.
///
/// # Safety
///
/// `cap` must be a live capability. `ccs` must be valid when used.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateArrBytesPinned(
    cap: *mut c_void,
    bytes: usize,
    alignment: usize,
    ccs: *mut c_void,
) -> *mut c_void {
    unsafe {
        ghc_rust_allocate_pinned_byte_array(cap, bytes, alignment, ccs, ARRAY_BYTES_HEADER, None)
    }
}
