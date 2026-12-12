core::arch::global_asm!(
    ".hidden ghc_rust_count_occupied",
    ".hidden ghc_rust_gc_thread_live_words",
);

/// Count occupied words in a block-descriptor chain.
///
/// # Safety
///
/// `head` must point to a valid descriptor chain or be null. The offsets
/// must identify its start, free, and link pointers. The callers must
/// synchronize descriptor updates. See Note [Rust occupied-block accounting]
/// in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_count_occupied(
    mut head: *const u8,
    start_offset: usize,
    free_offset: usize,
    link_offset: usize,
) -> usize {
    let mut words = 0usize;
    while !head.is_null() {
        let start = unsafe { head.add(start_offset).cast::<*const u8>().read_unaligned() };
        let free = unsafe { head.add(free_offset).cast::<*const u8>().read_unaligned() };
        let bytes = free.addr().wrapping_sub(start.addr()) as isize;
        let occupied = bytes / core::mem::size_of::<usize>() as isize;
        words = words.wrapping_add(occupied as usize);
        head = unsafe { head.add(link_offset).cast::<*const u8>().read_unaligned() };
    }
    words
}

/// Sum occupied descriptors and a GC thread's partial and scavenged words.
///
/// # Safety
///
/// `head` and the offsets must meet the requirements of
/// `ghc_rust_count_occupied`. The caller must keep the descriptor chain stable.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_gc_thread_live_words(
    head: *const u8,
    start_offset: usize,
    free_offset: usize,
    link_offset: usize,
    partial_words: usize,
    scavenged_words: usize,
) -> usize {
    unsafe { ghc_rust_count_occupied(head, start_offset, free_offset, link_offset) }
        .wrapping_add(partial_words)
        .wrapping_add(scavenged_words)
}
