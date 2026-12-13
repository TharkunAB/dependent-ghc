core::arch::global_asm!(".hidden ghc_rust_needed_for_generation");

/// Estimate the space needed for one generation in the next collection.
///
/// C reads the generation fields and the relaxed block counters. It also
/// selects the initial generation. The result uses native word arithmetic.
///
/// # Safety
///
/// `collect` must point to a writable 32-bit value.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_needed_for_generation(
    generation_no: u32,
    blocks: usize,
    generation_blocks: usize,
    max_blocks: usize,
    mark: bool,
    compact: bool,
    nonmoving_oldest: bool,
    collect: *mut u32,
) -> usize {
    let do_collect = generation_no == 0 || blocks > max_blocks;
    unsafe { collect.write(u32::from(do_collect)) };

    let mut needed = blocks;
    if do_collect {
        if mark {
            needed = needed
                .wrapping_add(generation_blocks / usize::BITS as usize)
                .wrapping_add(generation_blocks / 100);
        }
        if !compact && !nonmoving_oldest {
            needed = needed.wrapping_add(generation_blocks);
        }
    }
    needed
}
