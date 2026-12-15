use core::ffi::{c_char, c_void};
use core::ptr;

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
}

core::arch::global_asm!(".hidden ghc_rust_copy_rts_symbols");

/// Allocate and copy the RTS symbol table.
///
/// # Safety
///
/// `source` must point to `bytes` readable bytes. The source must not change
/// during the copy.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_rts_symbols(source: *const u8, bytes: usize) -> *mut c_void {
    let dest = unsafe { stgMallocBytes(bytes, c"getRtsSymbols".as_ptr()) }.cast::<u8>();
    unsafe { ptr::copy_nonoverlapping(source, dest, bytes) };
    dest.cast()
}
