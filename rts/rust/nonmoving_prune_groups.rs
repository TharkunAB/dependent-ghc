use core::ptr::null_mut;

core::arch::global_asm!(".hidden ghc_rust_prune_sorted_segments");

unsafe extern "C" {
    fn ghc_c_free_nonmoving_segment_group(segments: *const *mut u8, count: usize);
}

/// Relink partial megablocks and release complete free megablocks.
///
/// # Safety
///
/// `sorted` must contain `length` valid segment pointers in address order.
/// The caller must own these detached segments. `link_offset` must name each
/// segment's link pointer. `retained` must point to a writable word.
/// C holds the storage manager lock while it releases a complete group.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_prune_sorted_segments(
    sorted: *const *mut u8,
    length: usize,
    mblock_mask: usize,
    segments_per_mblock: usize,
    link_offset: usize,
    retained: *mut usize,
) -> *mut u8 {
    let mut head = null_mut();
    let mut kept = 0usize;
    let mut index = 0usize;

    while index < length {
        let first = unsafe { sorted.add(index).read() };
        let mblock = (first as usize) & !mblock_mask;
        let mut group_len = 1usize;
        while index + group_len < length {
            let next = unsafe { sorted.add(index + group_len).read() };
            if (next as usize) & !mblock_mask != mblock {
                break;
            }
            group_len += 1;
        }

        if group_len < segments_per_mblock {
            for offset in 0..group_len {
                let segment = unsafe { sorted.add(index + offset).read() };
                unsafe { segment.add(link_offset).cast::<*mut u8>().write(head) };
                head = segment;
                kept += 1;
            }
        } else {
            unsafe { ghc_c_free_nonmoving_segment_group(sorted.add(index), group_len) };
        }
        index += group_len;
    }

    unsafe { retained.write(kept) };
    head
}
