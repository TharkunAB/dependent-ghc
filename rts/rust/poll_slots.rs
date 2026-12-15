#![no_std]

use core::ffi::{c_char, c_int, c_short, c_void};
use core::mem::size_of;

core::arch::global_asm!(
    ".hidden ghc_rust_poll_new",
    ".hidden ghc_rust_poll_free",
    ".hidden ghc_rust_poll_grow",
    ".hidden ghc_rust_poll_insert",
    ".hidden ghc_rust_poll_remove",
);

// Match struct pollfd. Poll.c checks the layout for the Rust-enabled target.
#[repr(C)]
pub struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgReallocBytes(ptr: *mut c_void, size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn ghc_rust_grow_io_table(cap: *mut c_void, table: *mut c_void) -> c_int;
    fn ghc_rust_remove_io_entry(
        cap: *mut c_void,
        table: *mut c_void,
        index: c_int,
        slots_offset: usize,
        index_offset: usize,
    ) -> c_int;
    fn insertClosureTable(cap: *mut c_void, table: *mut c_void, op: *mut c_void) -> c_int;
    fn ghc_rust_poll_complete_slot(iomgr: *mut c_void, index: c_int, revents: c_short);
}

/// Reserve slot zero for the interrupt descriptor, even without preemption.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_poll_new(fd: c_int, events: c_short) -> *mut PollFd {
    unsafe {
        let full = stgMallocBytes(size_of::<PollFd>(), c"initCapabilityIOManagerPoll".as_ptr())
            .cast::<PollFd>();
        full.write(PollFd {
            fd,
            events,
            revents: 0,
        });
        full
    }
}

/// Release the full table, including the interrupt slot.
///
/// # Safety
///
/// The manager owns the allocation at `full` and has stopped polling.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_poll_free(full: *mut PollFd) {
    unsafe { stgFree(full.cast()) }
}

/// Grow the descriptor array only after the closure table has grown.
///
/// # Safety
///
/// The capability owns a full compact table with `old` entries. The allocation
/// at `full` holds the interrupt slot followed by those entries' descriptors.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_poll_grow(
    cap: *mut c_void,
    table: *mut c_void,
    full: *mut PollFd,
    old: c_int,
) -> *mut PollFd {
    let new = unsafe { ghc_rust_grow_io_table(cap, table) };
    if new == 0 {
        return core::ptr::null_mut();
    }
    // On x86-64 this byte count fits even for INT_MAX slots.
    let bytes = (new as usize + 1) * size_of::<PollFd>();
    unsafe {
        let grown =
            stgReallocBytes(full.cast(), bytes, c"Poll.c: enlargeTables".as_ptr()).cast::<PollFd>();
        let slots = grown.add(1);
        for i in old..new {
            slots.add(i as usize).write(PollFd {
                fd: -1,
                events: 0,
                revents: 0,
            });
        }
        grown
    }
}

/// Insert one pending request and initialize its matching poll slot.
///
/// # Safety
///
/// The capability owns the compact table and the request. The table has
/// space for the request. `slots` starts after the interrupt slot.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_poll_insert(
    cap: *mut c_void,
    table: *mut c_void,
    op: *mut c_void,
    slots: *mut PollFd,
    fd: c_int,
    events: c_short,
) -> c_int {
    unsafe {
        let index = insertClosureTable(cap, table, op);
        slots.add(index as usize).write(PollFd {
            fd,
            events,
            revents: 0,
        });
        index
    }
}

/// Apply the same compaction to the request table and the descriptor array.
///
/// # Safety
///
/// The capability owns the table and the request at `index`. C supplies the
/// heap offsets for this way. `slots` starts after the interrupt slot.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_poll_remove(
    cap: *mut c_void,
    table: *mut c_void,
    index: c_int,
    slots_offset: usize,
    index_offset: usize,
    slots: *mut PollFd,
) {
    unsafe {
        let from = ghc_rust_remove_io_entry(cap, table, index, slots_offset, index_offset);
        if from != index {
            slots
                .add(index as usize)
                .write(slots.add(from as usize).read());
        }
    }
}

/// Scan the dense poll slots and complete ready operations in slot order.
///
/// # Safety
///
/// The caller owns the poll manager and its count initialized slots
/// exclusively. The slot count and number ready satisfy 0 <= ready <= count.
/// The C completion function removes one entry by swapping the last slot into
/// its place. It does not resize or replace the slot array.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_poll_process_ready(
    iomgr: *mut c_void,
    slots: *mut PollFd,
    count: c_int,
    ready: c_int,
) -> c_int {
    let mut index = 0;
    let mut end = count;
    while index < end && count - end < ready {
        let revents = unsafe { (&raw const (*slots.add(index as usize)).revents).read() };
        if revents == 0 {
            index += 1;
        } else {
            // The completion callback moves the last slot here before it notifies the TSO.
            unsafe { ghc_rust_poll_complete_slot(iomgr, index, revents) };
            end -= 1;
        }
    }
    count - end
}
