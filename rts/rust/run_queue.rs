use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

unsafe extern "C" {
    fn setTSOLink(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
    fn setTSOPrev(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
}

core::arch::global_asm!(
    ".hidden ghc_rust_append_run_queue\n.hidden ghc_rust_push_run_queue\n.hidden ghc_rust_pop_run_queue\n.hidden ghc_rust_remove_run_queue"
);

#[repr(C)]
struct RunQueueLayout {
    head_offset: usize,
    tail_offset: usize,
    count_offset: usize,
    prev_offset: usize,
    link_offset: usize,
    end: *mut c_void,
}

/// Add a thread to the end of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass valid `cap`, `tso`, and layout pointers.
/// The thread's link must be the queue sentinel.
/// See Note [Rust run queue operations] in Schedule.c.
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
/// See Note [Rust run queue operations] in Schedule.c.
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

/// Remove and return the first thread in a capability's run queue.
///
/// # Safety
///
/// The caller must own `cap`, pass a valid nonempty queue and layout, and pass
/// its head as `tso`. See Note [Rust run queue operations] in Schedule.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_pop_run_queue(
    cap: *mut u8,
    tso: *mut u8,
    layout: *const RunQueueLayout,
) -> *mut c_void {
    let layout = unsafe { &*layout };
    let head = unsafe { cap.add(layout.head_offset).cast::<*mut c_void>() };
    let tail = unsafe { cap.add(layout.tail_offset).cast::<*mut c_void>() };
    let count = unsafe { cap.add(layout.count_offset).cast::<u32>() };
    let link = unsafe { tso.add(layout.link_offset).cast::<AtomicPtr<c_void>>() };
    unsafe {
        head.write((*link).load(Ordering::Relaxed));
        let next = (*link).load(Ordering::Relaxed);
        if next != layout.end {
            next.cast::<u8>()
                .add(layout.prev_offset)
                .cast::<*mut c_void>()
                .write(layout.end);
        }
        (*link).store(layout.end, Ordering::Relaxed);
        if head.read() == layout.end {
            tail.write(layout.end);
        }
        count.write(count.read().wrapping_sub(1));
    }
    tso.cast()
}

/// Remove a thread from its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass a linked `tso` and valid layout.
/// C checks the queue endpoints. See Note [Rust run queue operations] in Schedule.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_remove_run_queue(
    cap: *mut u8,
    tso: *mut u8,
    layout: *const RunQueueLayout,
) {
    let layout = unsafe { &*layout };
    let head = unsafe { cap.add(layout.head_offset).cast::<*mut c_void>() };
    let tail = unsafe { cap.add(layout.tail_offset).cast::<*mut c_void>() };
    let count = unsafe { cap.add(layout.count_offset).cast::<u32>() };
    let link = unsafe { tso.add(layout.link_offset).cast::<*mut c_void>() };
    let prev = unsafe { tso.add(layout.prev_offset).cast::<*mut c_void>() };
    let old_link = unsafe { link.read() };
    let old_prev = unsafe { prev.read() };
    unsafe {
        if old_prev == layout.end {
            head.write(old_link);
        } else {
            setTSOLink(cap.cast(), old_prev, old_link);
        }
        if old_link == layout.end {
            tail.write(old_prev);
        } else {
            setTSOPrev(cap.cast(), old_link, old_prev);
        }
        link.write(layout.end);
        prev.write(layout.end);
        count.write(count.read().wrapping_sub(1));
    }
}
