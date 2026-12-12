core::arch::global_asm!(
    ".hidden ghc_rust_count_blocks",
    ".hidden ghc_rust_sum_storage_words",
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
