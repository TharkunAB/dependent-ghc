use core::ffi::{c_int, c_void};
use core::mem::{offset_of, size_of};
use core::slice;

use super::native_code_ranges::NativeCodeRange;

#[repr(C)]
struct SectionIndex {
    start: usize,
    end: usize,
    object: *mut c_void,
}

#[repr(C)]
struct Section {
    start: *mut c_void,
    size: usize,
    kind: c_int,
    alloc: c_int,
    mapped_offset: usize,
    mapped_start: *mut c_void,
    mapped_size: usize,
    info: *mut c_void,
}

const _: () = {
    assert!(size_of::<SectionIndex>() == 24);
    assert!(offset_of!(SectionIndex, start) == 0);
    assert!(offset_of!(SectionIndex, end) == 8);
    assert!(offset_of!(SectionIndex, object) == 16);
    assert!(size_of::<Section>() == 56);
    assert!(offset_of!(Section, start) == 0);
    assert!(offset_of!(Section, size) == 8);
    assert!(offset_of!(Section, kind) == 16);
};

core::arch::global_asm!(
    ".hidden ghc_rust_find_section_idx",
    ".hidden ghc_rust_compact_section_indices",
    ".hidden ghc_rust_append_native_section_indices",
    ".hidden ghc_rust_append_object_section_indices",
);

/// Append the ranges of a dynamically loaded object.
///
/// # Safety
///
/// `output` must have room for every range in the list. The caller must keep
/// the list and output table stable during this call.
/// See Note [Section index insertion] in CheckUnload.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_append_native_section_indices(
    mut output: *mut SectionIndex,
    mut range: *const NativeCodeRange,
    object: *mut c_void,
) -> c_int {
    let mut count = 0;
    unsafe {
        while !range.is_null() {
            output.write(SectionIndex {
                start: (*range).start as usize,
                end: (*range).end as usize,
                object,
            });
            output = output.add(1);
            range = (*range).next;
            count += 1;
        }
    }
    count
}

/// Append the indexed sections of a statically loaded object.
///
/// # Safety
///
/// `sections` must name `n_sections` readable entries when the count is
/// positive. `output` must have room for that many entries. The caller must
/// keep both arrays stable during this call.
/// See Note [Section index insertion] in CheckUnload.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_append_object_section_indices(
    mut output: *mut SectionIndex,
    sections: *const Section,
    n_sections: c_int,
    other_kind: c_int,
    object: *mut c_void,
) -> c_int {
    let mut count = 0;
    unsafe {
        for index in 0..n_sections.max(0) as usize {
            let section = sections.add(index);
            if core::ptr::addr_of!((*section).kind).read() != other_kind {
                let start = core::ptr::addr_of!((*section).start).read() as usize;
                let size = core::ptr::addr_of!((*section).size).read();
                output.write(SectionIndex {
                    start,
                    end: start.wrapping_add(size),
                    object,
                });
                output = output.add(1);
                count += 1;
            }
        }
    }
    count
}

/// Return the last section that starts before `addr` if it contains `addr`.
///
/// # Safety
/// `indices` must point to `n_sections` sorted entries when the count is
/// positive.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_find_section_idx(
    indices: *const SectionIndex,
    n_sections: c_int,
    addr: usize,
) -> c_int {
    if n_sections <= 0 {
        return -1;
    }
    let entries = unsafe { slice::from_raw_parts(indices, n_sections as usize) };
    let upper = entries.partition_point(|entry| entry.start <= addr);
    if upper == 0 || addr >= entries[upper - 1].end {
        -1
    } else {
        (upper - 1) as c_int
    }
}

/// Remove empty object-section entries without changing survivor order.
///
/// # Safety
///
/// `indices` must point to `n_sections` writable entries when the count is
/// positive. The caller has exclusive access to the table.
/// See Note [Section index compaction] in CheckUnload.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_section_indices(
    indices: *mut SectionIndex,
    n_sections: c_int,
) -> c_int {
    let mut next = 0usize;
    unsafe {
        for index in 0..n_sections.max(0) as usize {
            let entry = indices.add(index);
            if !(*entry).object.is_null() {
                if index != next {
                    indices.add(next).write(entry.read());
                }
                next += 1;
            }
        }
    }
    next as c_int
}
