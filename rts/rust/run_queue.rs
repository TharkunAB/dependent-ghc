use core::ffi::c_void;

unsafe extern "C" {
    fn setTSOLink(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
    fn setTSOPrev(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
}

core::arch::global_asm!(".hidden ghc_rust_append_run_queue\n.hidden ghc_rust_push_run_queue");

#[repr(C)]
struct RunQueueLayout {
    head_offset: usize,
    tail_offset: usize,
    count_offset: usize,
    prev_offset: usize,
    end: *mut c_void,
}

/// Add a thread to the end of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass valid `cap`, `tso`, and layout pointers.
/// The thread's link must be the queue sentinel.
/// See Note [Rust run queue insertion] in Schedule.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_append_run_queue(
    cap: *mut u8,
    tso: *mut u8,
    layout: *const RunQueueLayout,
) {
    let layout = unsafe { &*layout };
    let head = unsafe { cap.add(layout.head_offset).cast::<*mut c_void>() };
    let tail = unsafe { cap.add(layout.tail_offset).cast::<*mut c_void>() };
    let count = unsafe { cap.add(layout.count_offset).cast::<u32>() };
    if unsafe { head.read() } == layout.end {
        unsafe {
            head.write(tso.cast());
            tso.add(layout.prev_offset)
                .cast::<*mut c_void>()
                .write(layout.end);
        }
    } else {
        let old_tail = unsafe { tail.read() };
        unsafe {
            setTSOLink(cap.cast(), old_tail, tso.cast());
            setTSOPrev(cap.cast(), tso.cast(), old_tail);
        }
    }
    unsafe {
        tail.write(tso.cast());
        count.write(count.read().wrapping_add(1));
    }
}

/// Put a thread at the start of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass valid `cap`, `tso`, and layout pointers.
/// See Note [Rust run queue insertion] in Schedule.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_push_run_queue(
    cap: *mut u8,
    tso: *mut u8,
    layout: *const RunQueueLayout,
) {
    let layout = unsafe { &*layout };
    let head = unsafe { cap.add(layout.head_offset).cast::<*mut c_void>() };
    let tail = unsafe { cap.add(layout.tail_offset).cast::<*mut c_void>() };
    let count = unsafe { cap.add(layout.count_offset).cast::<u32>() };
    let old_head = unsafe { head.read() };
    unsafe {
        setTSOLink(cap.cast(), tso.cast(), old_head);
        tso.add(layout.prev_offset)
            .cast::<*mut c_void>()
            .write(layout.end);
        if old_head != layout.end {
            setTSOPrev(cap.cast(), old_head, tso.cast());
        }
        head.write(tso.cast());
        if tail.read() == layout.end {
            tail.write(tso.cast());
        }
        count.write(count.read().wrapping_add(1));
    }
}
