#![no_std]

use core::ffi::c_void;

include!(env!("GC_AUX_NATIVE_LAYOUT_RS"));

const _: () = assert!(HEAP_RANGE_BYTES >= 2 * core::mem::size_of::<usize>());
const _: () = assert!(HEAP_RANGE_BEGIN == 0 && HEAP_RANGE_END == 8);

unsafe extern "C" {
    static mblock_address_space: u8;
    fn ghc_rust_is_alive_large(
        pointer: *mut u8,
        range: *const u8,
        compact_flags: unsafe extern "C" fn(*mut u8) -> *const u16,
    ) -> *mut u8;
    fn ghc_rust_mark_cafs(
        evac: unsafe extern "C" fn(*mut c_void, *mut *mut u8),
        user: *mut c_void,
        payload_offset: usize,
    );
    fn ghc_rust_revert_cafs(payload_offset: usize);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    core::ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Compact region liveness]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A closure can live after the first block in a compact region. The region
// owner records the GC state. Resolve that owner before reading its flags.

unsafe extern "C" fn compact_owner_flags(closure: *mut u8) -> *const u16 {
    unsafe {
        let descriptor = descriptor_for(closure);
        let head = if read::<u32>(descriptor, BD_BLOCKS) == 0 {
            read::<*mut u8>(descriptor, BD_LINK)
        } else {
            descriptor
        };
        let block = read::<*mut u8>(head, BD_START);
        let owner = read::<*mut u8>(block, COMPACT_OWNER);
        descriptor_for(owner).add(BD_FLAGS).cast()
    }
}

/// Return a closure's live address before compaction, or null if it died.
///
/// # Safety
///
/// `pointer` is a closure pointer. The GC owns the heap during this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn isAlive(pointer: *mut u8) -> *mut u8 {
    unsafe {
        ghc_rust_is_alive_large(
            pointer,
            (&raw const mblock_address_space).cast(),
            compact_owner_flags,
        )
    }
}

/// Restore the saved info tables of revertible CAFs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn revertCAFs() {
    unsafe { ghc_rust_revert_cafs(CAF_PAYLOAD) }
}

/// Visit CAF roots and mark their owning object code.
///
/// # Safety
///
/// `evac` must update each supplied root according to GC rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCAFs(
    evac: unsafe extern "C" fn(*mut c_void, *mut *mut u8),
    user: *mut c_void,
) {
    unsafe { ghc_rust_mark_cafs(evac, user, CAF_PAYLOAD) }
}
