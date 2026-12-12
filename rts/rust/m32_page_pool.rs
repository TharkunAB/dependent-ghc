core::arch::global_asm!(".hidden ghc_rust_m32_take_pool_page");

/// Link a mapped page batch into the free pool and take its first page.
///
/// # Safety
///
/// The caller must own the pool. `pool` and `pool_size` must be writable.
/// If `new_chunk` is non-null, it must contain `new_page_count` pages of
/// `page_size` bytes. `next_offset` must name each page's next pointer.
/// If `new_chunk` is null, the pool must contain a page.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_m32_take_pool_page(
    pool: *mut *mut u8,
    pool_size: *mut u32,
    new_chunk: *mut u8,
    page_size: usize,
    new_page_count: u32,
    next_offset: usize,
) -> *mut u8 {
    unsafe {
        if !new_chunk.is_null() {
            let old_head = pool.read();
            for index in 0..new_page_count as usize {
                let page = new_chunk.add(index * page_size);
                let next = if index + 1 == new_page_count as usize {
                    old_head
                } else {
                    new_chunk.add((index + 1) * page_size)
                };
                page.add(next_offset).cast::<*mut u8>().write(next);
            }
            pool.write(new_chunk);
            pool_size.write(pool_size.read().wrapping_add(new_page_count));
        }

        let page = pool.read();
        let next = page.add(next_offset).cast::<*mut u8>().read();
        pool.write(next);
        pool_size.write(pool_size.read().wrapping_sub(1));
        page
    }
}
