use core::ffi::c_void;
use core::ptr;

core::arch::global_asm!(".hidden ghc_rust_stm_lookup_entry");

#[repr(C)]
struct StmEntryLookupLayout {
    enclosing_trec_offset: usize,
    current_chunk_offset: usize,
    prev_chunk_offset: usize,
    next_entry_idx_offset: usize,
    entries_offset: usize,
    entry_size: usize,
    tvar_offset: usize,
    full_chunk_entries: usize,
    no_trec: *mut u8,
    end_chunk: *mut u8,
    trace_chunk: Option<unsafe extern "C" fn(*mut u8, *mut u8, usize)>,
}

/// Find the first matching TVar entry in a transaction and its parents.
///
/// # Safety
///
/// The caller must own the capability and keep all transaction records stable.
/// The layout offsets must name aligned fields in valid records and chunks.
/// The callback may log, but it must not change the records. The owner slot
/// can be null; when nonnull it must be writable.
/// See Note [Rust STM entry lookup] in STM.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stm_lookup_entry(
    mut trec: *mut u8,
    tvar: *mut c_void,
    owner: *mut *mut u8,
    layout: *const StmEntryLookupLayout,
) -> *mut c_void {
    let layout = unsafe { &*layout };
    while trec != layout.no_trec {
        let mut chunk = unsafe {
            trec.add(layout.current_chunk_offset)
                .cast::<*mut u8>()
                .read()
        };
        let mut limit = unsafe {
            chunk
                .add(layout.next_entry_idx_offset)
                .cast::<usize>()
                .read()
        };
        if let Some(trace) = layout.trace_chunk {
            unsafe { trace(trec, chunk, limit) };
        }
        while chunk != layout.end_chunk {
            for index in 0..limit {
                let entry = unsafe { chunk.add(layout.entries_offset + index * layout.entry_size) };
                let entry_tvar =
                    unsafe { entry.add(layout.tvar_offset).cast::<*mut c_void>().read() };
                if entry_tvar == tvar {
                    if !owner.is_null() {
                        unsafe { owner.write(trec) };
                    }
                    return entry.cast();
                }
            }
            chunk = unsafe { chunk.add(layout.prev_chunk_offset).cast::<*mut u8>().read() };
            limit = layout.full_chunk_entries;
        }
        trec = unsafe {
            trec.add(layout.enclosing_trec_offset)
                .cast::<*mut u8>()
                .read()
        };
    }
    ptr::null_mut()
}
