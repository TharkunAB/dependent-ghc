core::arch::global_asm!(".hidden ghc_rust_scavenge_bitmap_slots");

/// Select pointer slots from one chunk of a small bitmap.
///
/// A zero bit marks a pointer. Bits beyond the bitmap word are zero.
///
/// # Safety
///
/// `payload` contains `size` slots. `start` does not exceed `size`.
/// `selected` has room for 64 slot addresses. C evacuates the selected slots.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_scavenge_bitmap_slots(
    payload: *mut usize,
    size: usize,
    bitmap: usize,
    start: usize,
    selected: *mut *mut usize,
) -> u32 {
    let count = (size - start).min(64);
    let mut found = 0usize;
    for offset in 0..count {
        let index = start + offset;
        if index >= usize::BITS as usize || bitmap >> index & 1 == 0 {
            unsafe { selected.add(found).write(payload.add(index)) };
            found += 1;
        }
    }
    found as u32
}
