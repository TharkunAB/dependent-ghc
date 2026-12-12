core::arch::global_asm!(".hidden ghc_rust_compact_move");

/// Copy closure words in increasing address order.
///
/// # Safety
///
/// `from` must contain `size` readable words. `to` must contain `size`
/// writable words. The regions may overlap. This helper copies in increasing
/// address order. See Note [Compaction word move] in Compact.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_move(to: *mut usize, from: *const usize, size: usize) {
    for index in 0..size {
        unsafe { to.add(index).write(from.add(index).read()) };
    }
}
