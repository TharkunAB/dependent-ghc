use core::{
    ffi::{c_char, c_int, c_void},
    mem::size_of,
};

core::arch::global_asm!(
    ".hidden ghc_rust_spt_new_entry",
    ".hidden ghc_rust_spt_free_entry",
);

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
core::arch::global_asm!(
    ".hidden ghc_rust_spt_hash_fingerprint",
    ".hidden ghc_rust_spt_compare_fingerprint",
);

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use super::hash_insert::{Table, ghc_rust_hash_word};

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(allocation: *mut c_void);
    fn getStablePtr(closure: *mut c_void) -> *mut c_void;
    fn freeStablePtr(root: *mut c_void);
}

/// Allocate a cell, then create its stable pointer root.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_spt_new_entry(closure: *mut c_void) -> *mut *mut c_void {
    unsafe {
        let entry = stgMallocBytes(size_of::<*mut c_void>(), c"hs_spt_insert: entry".as_ptr())
            .cast::<*mut c_void>();
        entry.write(getStablePtr(closure));
        entry
    }
}

/// Release the root before freeing its cell.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_spt_free_entry(entry: *mut c_void) {
    unsafe {
        freeStablePtr(entry.cast::<*mut c_void>().read());
        stgFree(entry);
    }
}

/// Hash the second word of a static pointer key.
///
/// # Safety
///
/// `key` must point to two readable 64-bit words. `table` must remain stable.
/// See Note [Static pointer fingerprint callbacks] in StaticPtrTable.c.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_spt_hash_fingerprint(
    table: *const Table,
    key: usize,
) -> c_int {
    unsafe { ghc_rust_hash_word(table, (key as *const u64).add(1).read() as usize) }
}

/// Compare both words of two static pointer keys.
///
/// # Safety
///
/// Each key must point to two readable 64-bit words.
/// See Note [Static pointer fingerprint callbacks] in StaticPtrTable.c.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_spt_compare_fingerprint(a: usize, b: usize) -> c_int {
    unsafe {
        let first = a as *const u64;
        let second = b as *const u64;
        (first.read() == second.read() && first.add(1).read() == second.add(1).read()) as c_int
    }
}
