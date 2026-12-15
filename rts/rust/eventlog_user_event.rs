use core::ffi::c_char;
use core::ptr::copy_nonoverlapping;

#[repr(C)]
struct EventsBuf {
    begin: *mut u8,
    pos: *mut u8,
    marker: *mut u8,
    size: u64,
}

type Flush = unsafe extern "C" fn(*mut EventsBuf);

unsafe extern "C" {
    fn strlen(text: *const c_char) -> usize;
    fn stat_getElapsedTime() -> i64;
    fn errorBelch(format: *const c_char, ...);
}

core::arch::global_asm!(
    ".hidden ghc_rust_post_user_text_event",
    ".hidden ghc_rust_post_user_binary_event",
    ".hidden ghc_rust_post_thread_label",
    ".hidden ghc_rust_post_heap_event",
    ".hidden ghc_rust_post_heap_info",
    ".hidden ghc_rust_post_gc_stats",
    ".hidden ghc_rust_post_mem_return",
    ".hidden ghc_rust_post_task_create",
    ".hidden ghc_rust_post_task_migrate",
    ".hidden ghc_rust_post_task_delete",
    ".hidden ghc_rust_post_conc_flush",
    ".hidden ghc_rust_post_conc_mark_end",
);

fn has_room(buffer: *mut EventsBuf, bytes: usize) -> bool {
    unsafe {
        let begin = (*buffer).begin.addr();
        let pos = (*buffer).pos.addr();
        let size = (*buffer).size as usize;
        pos >= begin && bytes <= size && pos - begin <= size - bytes
    }
}

unsafe fn write_bytes<const N: usize>(pos: &mut *mut u8, bytes: [u8; N]) {
    unsafe {
        copy_nonoverlapping(bytes.as_ptr(), *pos, N);
        *pos = (*pos).add(N);
    }
}

unsafe fn fixed_header(buffer: *mut EventsBuf, event_type: u16) -> *mut u8 {
    let mut pos = unsafe { (*buffer).pos };
    unsafe {
        write_bytes(&mut pos, event_type.to_be_bytes());
        write_bytes(&mut pos, (stat_getElapsedTime() as u64).to_be_bytes());
    }
    pos
}

/// Write a variable-length event to a capability's event buffer.
///
/// The caller owns the capability. It serializes access to its buffer.
unsafe fn post_event(
    buffer: *mut EventsBuf,
    event_type: u16,
    message: *const u8,
    size: usize,
    thread_id: Option<u32>,
    flush: Flush,
) {
    const HEADER_BYTES: usize = 2 + 8 + 2;
    let prefix_bytes = if thread_id.is_some() { 4 } else { 0 };
    if size > u16::MAX as usize - prefix_bytes {
        unsafe { errorBelch(c"Event size exceeds EVENT_PAYLOAD_SIZE_MAX, bail out".as_ptr()) };
        return;
    }

    let payload_size = size + prefix_bytes;
    let bytes = HEADER_BYTES + payload_size;
    if !has_room(buffer, bytes) {
        unsafe { flush(buffer) };
        if !has_room(buffer, bytes) {
            unsafe { errorBelch(c"Event size exceeds buffer size, bail out".as_ptr()) };
            return;
        }
    }

    unsafe {
        let pos = (*buffer).pos;
        let timestamp = stat_getElapsedTime() as u64;
        copy_nonoverlapping(event_type.to_be_bytes().as_ptr(), pos, 2);
        copy_nonoverlapping(timestamp.to_be_bytes().as_ptr(), pos.add(2), 8);
        copy_nonoverlapping((payload_size as u16).to_be_bytes().as_ptr(), pos.add(10), 2);
        if let Some(id) = thread_id {
            copy_nonoverlapping(id.to_be_bytes().as_ptr(), pos.add(HEADER_BYTES), 4);
        }
        if size != 0 {
            copy_nonoverlapping(message, pos.add(HEADER_BYTES + prefix_bytes), size);
        }
        (*buffer).pos = pos.add(bytes);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_user_text_event(
    buffer: *mut EventsBuf,
    event_type: u16,
    message: *const c_char,
    flush: Flush,
) {
    let size = unsafe { strlen(message) };
    unsafe { post_event(buffer, event_type, message.cast(), size, None, flush) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_user_binary_event(
    buffer: *mut EventsBuf,
    event_type: u16,
    message: *const u8,
    size: usize,
    flush: Flush,
) {
    unsafe { post_event(buffer, event_type, message, size, None, flush) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_thread_label(
    buffer: *mut EventsBuf,
    event_type: u16,
    thread_id: u32,
    label: *const c_char,
    len: usize,
    flush: Flush,
) {
    unsafe {
        post_event(
            buffer,
            event_type,
            label.cast(),
            len,
            Some(thread_id),
            flush,
        )
    };
}

/// Write a heap allocation, size, blocks, or live-data record.
///
/// # Safety
///
/// C must own the buffer and reserve the fixed event size before this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_heap_event(
    buffer: *mut EventsBuf,
    event_type: u16,
    capset: u32,
    value: u64,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, capset.to_be_bytes());
        write_bytes(&mut pos, value.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write the heap configuration record.
///
/// # Safety
///
/// C must own the buffer and reserve the fixed event size before this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_heap_info(
    buffer: *mut EventsBuf,
    event_type: u16,
    capset: u32,
    generations: u32,
    max_heap: u64,
    allocation_area: u64,
    mblock_size: u64,
    block_size: u64,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, capset.to_be_bytes());
        write_bytes(&mut pos, (generations as u16).to_be_bytes());
        write_bytes(&mut pos, max_heap.to_be_bytes());
        write_bytes(&mut pos, allocation_area.to_be_bytes());
        write_bytes(&mut pos, mblock_size.to_be_bytes());
        write_bytes(&mut pos, block_size.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write the collection statistics record.
///
/// # Safety
///
/// C must own the buffer and reserve the fixed event size before this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_gc_stats(
    buffer: *mut EventsBuf,
    event_type: u16,
    capset: u32,
    generation: u32,
    copied: u64,
    slop: u64,
    fragmentation: u64,
    parallel_threads: u32,
    parallel_max_copied: u64,
    parallel_total_copied: u64,
    parallel_balanced_copied: u64,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, capset.to_be_bytes());
        write_bytes(&mut pos, (generation as u16).to_be_bytes());
        write_bytes(&mut pos, copied.to_be_bytes());
        write_bytes(&mut pos, slop.to_be_bytes());
        write_bytes(&mut pos, fragmentation.to_be_bytes());
        write_bytes(&mut pos, parallel_threads.to_be_bytes());
        write_bytes(&mut pos, parallel_max_copied.to_be_bytes());
        write_bytes(&mut pos, parallel_total_copied.to_be_bytes());
        write_bytes(&mut pos, parallel_balanced_copied.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a memory-return record.
///
/// # Safety
///
/// C must own the buffer and reserve the fixed event size before this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_mem_return(
    buffer: *mut EventsBuf,
    event_type: u16,
    capset: u32,
    current: u32,
    needed: u32,
    returned: u32,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, capset.to_be_bytes());
        write_bytes(&mut pos, current.to_be_bytes());
        write_bytes(&mut pos, needed.to_be_bytes());
        write_bytes(&mut pos, returned.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a task creation record after C reserves the fixed event size.
///
/// # Safety
///
/// C owns `buffer` and holds its event buffer lock.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_task_create(
    buffer: *mut EventsBuf,
    event_type: u16,
    task_id: u64,
    capno: u16,
    tid: u64,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, task_id.to_be_bytes());
        write_bytes(&mut pos, capno.to_be_bytes());
        write_bytes(&mut pos, tid.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a task migration record after C reserves the fixed event size.
///
/// # Safety
///
/// C owns `buffer` and holds its event buffer lock.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_task_migrate(
    buffer: *mut EventsBuf,
    event_type: u16,
    task_id: u64,
    capno: u16,
    new_capno: u16,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, task_id.to_be_bytes());
        write_bytes(&mut pos, capno.to_be_bytes());
        write_bytes(&mut pos, new_capno.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a task deletion record after C reserves the fixed event size.
///
/// # Safety
///
/// C owns `buffer` and holds its event buffer lock.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_task_delete(
    buffer: *mut EventsBuf,
    event_type: u16,
    task_id: u64,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, task_id.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a concurrent remembered-set flush record.
///
/// # Safety
///
/// C owns the capability's event buffer and reserves the fixed event size.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_conc_flush(buffer: *mut EventsBuf, event_type: u16, capno: u16) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, capno.to_be_bytes());
        (*buffer).pos = pos;
    }
}

/// Write a concurrent mark end record after C reserves the fixed event size.
///
/// # Safety
///
/// C owns `buffer` and holds its event buffer lock.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_post_conc_mark_end(
    buffer: *mut EventsBuf,
    event_type: u16,
    count: u32,
) {
    let mut pos = unsafe { fixed_header(buffer, event_type) };
    unsafe {
        write_bytes(&mut pos, count.to_be_bytes());
        (*buffer).pos = pos;
    }
}
