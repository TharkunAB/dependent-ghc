use core::ptr::null_mut;

core::arch::global_asm!(".hidden ghc_rust_grab_local_todo_block");

unsafe extern "C" {
    fn popWSDeque(queue: *mut u8) -> *mut u8;
}

/// Take a block from the local overflow list or the work deque.
///
/// # Safety
///
/// The caller must own the workspace and its deque. The offsets must name
/// the queue, overflow head, overflow count, and descriptor link fields.
/// The workspace and descriptors must stay valid for this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_grab_local_todo_block(
    ws: *mut u8,
    queue_offset: usize,
    overflow_offset: usize,
    overflow_count_offset: usize,
    link_offset: usize,
) -> *mut u8 {
    unsafe {
        let overflow = ws.add(overflow_offset).cast::<*mut u8>();
        let block = overflow.read();
        if !block.is_null() {
            let link = block.add(link_offset).cast::<*mut u8>();
            overflow.write(link.read());
            link.write(null_mut());
            let count = ws.add(overflow_count_offset).cast::<u32>();
            count.write(count.read().wrapping_sub(1));
            block
        } else {
            let queue = ws.add(queue_offset).cast::<*mut u8>().read();
            popWSDeque(queue)
        }
    }
}
