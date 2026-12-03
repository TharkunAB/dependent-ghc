use core::ffi::c_int;

const FLAG_COUNT: usize = 8;

/// Read one byte from the C trace-flag cache.
///
/// # Safety
///
/// `cache` must point to the eight-byte cache checked at the C call site.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_get_trace_flag(cache: *const u8, flag: c_int) -> bool {
    let index = flag as usize;
    index < FLAG_COUNT && unsafe { cache.add(index).read() != 0 }
}

/// Write one byte in the C trace-flag cache.
///
/// # Safety
///
/// `cache` must point to the eight-byte cache checked at the C call site.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_set_trace_flag(cache: *mut u8, flag: c_int, value: bool) {
    let index = flag as usize;
    if index < FLAG_COUNT {
        unsafe { cache.add(index).write(value as u8) };
    }
}
