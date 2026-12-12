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
);

fn has_room(buffer: *mut EventsBuf, bytes: usize) -> bool {
    unsafe {
        let begin = (*buffer).begin.addr();
        let pos = (*buffer).pos.addr();
        let size = (*buffer).size as usize;
        pos >= begin && bytes <= size && pos - begin <= size - bytes
    }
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
