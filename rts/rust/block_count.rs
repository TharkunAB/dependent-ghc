core::arch::global_asm!(
    ".hidden ghc_rust_count_blocks",
    ".hidden ghc_rust_sum_storage_words",
    ".hidden ghc_rust_gen_uncopied_words",
    ".hidden ghc_rust_gen_uncopied_blocks",
    ".hidden ghc_rust_gc_thread_live_blocks",
);

// BlockAlloc.c supplies the descriptor offsets and megablock geometry.
// See Note [Counting allocated blocks] in BlockAlloc.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_count_blocks(
    mut bd: *const u8,
    link_offset: usize,
    blocks_offset: usize,
    megablock_shift: usize,
    descriptor_blocks: usize,
) -> usize {
    let mut count = 0usize;
    while !bd.is_null() {
        let blocks = unsafe { bd.add(blocks_offset).cast::<u32>().read() as usize };
        let correction = descriptor_blocks.wrapping_mul(blocks >> megablock_shift);
        count = count.wrapping_add(blocks).wrapping_sub(correction);
        bd = unsafe { bd.add(link_offset).cast::<*const u8>().read() };
    }
    count
}

/// Sum a GC thread's descriptor, partial, and scavenged blocks.
///
/// # Safety
///
/// `head` must point to a valid descriptor chain or be null. The offsets
/// must identify the link pointer and 32-bit block count in each descriptor.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_gc_thread_live_blocks(
    head: *const u8,
    link_offset: usize,
    blocks_offset: usize,
    partial_blocks: usize,
    scavenged_blocks: usize,
) -> usize {
    unsafe { ghc_rust_count_blocks(head, link_offset, blocks_offset, 0, 0) }
        .wrapping_add(partial_blocks)
        .wrapping_add(scavenged_blocks)
}

/// Sum one native word field from each storage record.
///
/// # Safety
///
/// `records` must point to `count` valid records with the supplied stride.
/// Each field offset must name an aligned native word inside its record.
/// See Note [Rust storage totals] in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_sum_storage_words(
    records: *const u8,
    count: u32,
    stride: usize,
    field_offset: usize,
    scale: usize,
    initial: usize,
) -> usize {
    let mut total = initial;
    for index in 0..count as usize {
        let value = unsafe {
            records
                .add(index * stride + field_offset)
                .cast::<usize>()
                .read()
        };
        total = total.wrapping_add(value.wrapping_mul(scale));
    }
    total
}

/// Count live words outside the copying collector.
///
/// C supplies the generation fields and nonmoving state. Arithmetic wraps
/// at the native word width, as in the original C calculation.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_gen_uncopied_words(
    large_words: usize,
    compact_blocks: usize,
    block_words: usize,
    nonmoving_oldest: bool,
    live_estimate: usize,
    generation_words: usize,
    nonmoving_large_words: usize,
    nonmoving_compact_words: usize,
) -> usize {
    let mut total = large_words.wrapping_add(compact_blocks.wrapping_mul(block_words));
    if nonmoving_oldest {
        let live_words = if live_estimate != 0 {
            live_estimate
        } else {
            generation_words
        };
        total = total
            .wrapping_add(live_words)
            .wrapping_add(nonmoving_large_words)
            .wrapping_add(nonmoving_compact_words);
    }
    total
}

/// Count live blocks outside the copying collector.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_gen_uncopied_blocks(
    large_blocks: usize,
    compact_blocks: usize,
    nonmoving_oldest: bool,
    nonmoving_large_blocks: usize,
    nonmoving_marked_large_blocks: usize,
    nonmoving_compact_blocks: usize,
    nonmoving_marked_compact_blocks: usize,
) -> usize {
    let mut total = large_blocks.wrapping_add(compact_blocks);
    if nonmoving_oldest {
        total = total
            .wrapping_add(nonmoving_large_blocks)
            .wrapping_add(nonmoving_marked_large_blocks)
            .wrapping_add(nonmoving_compact_blocks)
            .wrapping_add(nonmoving_marked_compact_blocks);
    }
    total
}
