core::arch::global_asm!(
    ".hidden ghc_rust_check_small_bitmap",
    ".hidden ghc_rust_check_large_bitmap",
);

/// Check the closure slots selected by a small bitmap.
///
/// # Safety
///
/// `payload` must contain `size` readable words. `check` must accept each
/// selected word as a closure pointer. The caller must keep both valid.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_check_small_bitmap(
    payload: *const usize,
    mut bitmap: usize,
    size: u32,
    check: unsafe extern "C" fn(*const u8),
) {
    for index in 0..size as usize {
        if bitmap & 1 == 0 {
            let closure = unsafe { payload.add(index).cast::<*const u8>().read() };
            unsafe { check(closure) };
        }
        bitmap >>= 1;
    }
}

/// Check the closure slots selected by a large bitmap.
///
/// # Safety
///
/// `payload` must contain `size` readable words. `bitmap` must contain enough
/// words to cover those slots. `check` must accept each selected closure.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_check_large_bitmap(
    payload: *const usize,
    bitmap: *const usize,
    size: u32,
    check: unsafe extern "C" fn(*const u8),
) {
    let mut index = 0usize;
    let mut bitmap_index = 0usize;
    while index < size as usize {
        let mut bits = unsafe { bitmap.add(bitmap_index).read() };
        let count = (size as usize - index).min(usize::BITS as usize);
        for offset in 0..count {
            if bits & 1 == 0 {
                let closure = unsafe { payload.add(index + offset).cast::<*const u8>().read() };
                unsafe { check(closure) };
            }
            bits >>= 1;
        }
        index += count;
        bitmap_index += 1;
    }
}
