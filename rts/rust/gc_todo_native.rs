#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU16, Ordering};

include!(env!("GC_TODO_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();

unsafe extern "C" {
    fn allocGroupOnNode(node: u32, blocks: usize) -> *mut u8;
    fn freeGroup(descriptor: *mut c_void);
    fn pushWSDeque(deque: *mut c_void, descriptor: *mut c_void) -> bool;
    fn ghc_rust_grab_local_todo_block(
        workspace: *mut u8,
        queue_offset: usize,
        overflow_offset: usize,
        overflow_count_offset: usize,
        link_offset: usize,
    ) -> *mut u8;
    fn barf(format: *const c_char, ...) -> !;
}
#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn checked_end(start: *mut usize, words: usize) -> *mut usize {
    let Some(bytes) = words.checked_mul(WORD_BYTES) else {
        unsafe { barf(c"native GC todo block size overflow".as_ptr()) };
    };
    let Some(end) = start.addr().checked_add(bytes) else {
        unsafe { barf(c"native GC todo block address overflow".as_ptr()) };
    };
    ptr::with_exposed_provenance_mut(end)
}

/// Move a completed block to the workspace's scanned list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn push_scanned_block(descriptor: *mut u8, workspace: *mut u8) {
    unsafe {
        let start: *mut usize = read(descriptor, BD_START);
        let free: *mut usize = read(descriptor, BD_FREE);
        let blocks = read::<u32>(descriptor, BD_BLOCKS) as usize;
        write(
            descriptor,
            BD_LINK,
            read::<*mut u8>(workspace, WS_SCAVD_LIST),
        );
        write(workspace, WS_SCAVD_LIST, descriptor);
        let count = read::<usize>(workspace, WS_N_SCAVD_BLOCKS);
        write(workspace, WS_N_SCAVD_BLOCKS, count + blocks);
        let words = read::<usize>(workspace, WS_N_SCAVD_WORDS);
        write(
            workspace,
            WS_N_SCAVD_WORDS,
            words + (free.addr() - start.addr()) / WORD_BYTES,
        );
    }
}

/// Allocate an evacuated to-space block for one sequential GC workspace.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn alloc_todo_block(workspace: *mut u8, size_words: u32) -> *mut usize {
    unsafe {
        let blocks = (size_words as usize).max(1).div_ceil(BLOCK_WORDS);
        let descriptor = allocGroupOnNode(0, blocks);
        let generation: *mut u8 = read(workspace, WS_GEN);
        let destination: *mut u8 = read(generation, GEN_TO);
        write(descriptor, BD_GEN, generation);
        write(
            descriptor,
            BD_GEN_NO,
            read::<u32>(generation, GEN_NO) as u16,
        );
        write(
            descriptor,
            BD_DEST_NO,
            read::<u32>(destination, GEN_NO) as u16,
        );
        let start: *mut usize = read(descriptor, BD_START);
        write(descriptor, BD_FREE, start);
        write(descriptor, BD_SCAN, start);
        write(descriptor, BD_LINK, ptr::null_mut::<u8>());
        AtomicU16::from_ptr(descriptor.add(BD_FLAGS).cast())
            .store(BF_EVACUATED_VALUE as u16, Ordering::Release);
        let limit = checked_end(start, blocks * BLOCK_WORDS);
        let work_limit = checked_end(start, WORK_UNIT_WORDS_VALUE.max(size_words as usize));
        write(workspace, WS_TODO_BD, descriptor);
        write(workspace, WS_TODO_FREE, start);
        write(workspace, WS_TODO_LIM, limit.min(work_limit));
        start
    }
}

/// Replace a full to-space block and return room for the current closure.
///
/// The caller has already increased `todo_free` by `size_words`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn todo_block_full(size_words: u32, workspace: *mut u8) -> *mut usize {
    unsafe {
        if size_words == 0 {
            barf(c"native GC todo block: zero object size".as_ptr());
        }
        let previous_free =
            read::<*mut usize>(workspace, WS_TODO_FREE).wrapping_sub(size_words as usize);
        let descriptor: *mut u8 = read(workspace, WS_TODO_BD);
        let gc_thread: *mut u8 = read(workspace, WS_MY_GCT);
        let old_free: *mut usize = read(descriptor, BD_FREE);
        if previous_free.addr() < old_free.addr() {
            barf(c"native GC todo block: free pointer moved backward".as_ptr());
        }
        let copied = read::<usize>(gc_thread, GCT_COPIED);
        write(
            gc_thread,
            GCT_COPIED,
            copied + (previous_free.addr() - old_free.addr()) / WORD_BYTES,
        );
        AtomicPtr::from_ptr(descriptor.add(BD_FREE).cast()).store(previous_free, Ordering::Relaxed);
        if descriptor != read::<*mut u8>(gc_thread, GCT_SCAN_BD) {
            let scan: *mut usize = read(descriptor, BD_SCAN);
            if scan == previous_free {
                if previous_free == read::<*mut usize>(descriptor, BD_START) {
                    freeGroup(descriptor.cast());
                } else {
                    push_scanned_block(descriptor, workspace);
                }
            } else {
                let deque: *mut c_void = read(workspace, WS_TODO_Q);
                if !pushWSDeque(deque, descriptor.cast()) {
                    write(
                        descriptor,
                        BD_LINK,
                        read::<*mut u8>(workspace, WS_TODO_OVERFLOW),
                    );
                    write(workspace, WS_TODO_OVERFLOW, descriptor);
                    let overflow = read::<u32>(workspace, WS_N_TODO_OVERFLOW) + 1;
                    write(workspace, WS_N_TODO_OVERFLOW, overflow);
                    let maximum = read::<usize>(gc_thread, GCT_MAX_N_TODO_OVERFLOW);
                    write(
                        gc_thread,
                        GCT_MAX_N_TODO_OVERFLOW,
                        maximum.max(overflow as usize),
                    );
                }
            }
        }
        write(workspace, WS_TODO_BD, ptr::null_mut::<u8>());
        write(workspace, WS_TODO_FREE, ptr::null_mut::<usize>());
        write(workspace, WS_TODO_LIM, ptr::null_mut::<usize>());
        let start = alloc_todo_block(workspace, size_words);
        write(workspace, WS_TODO_FREE, start.add(size_words as usize));
        start
    }
}

/// Take one pending scan block from the local workspace.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn grab_local_todo_block(workspace: *mut u8) -> *mut u8 {
    unsafe {
        ghc_rust_grab_local_todo_block(
            workspace,
            WS_TODO_Q,
            WS_TODO_OVERFLOW,
            WS_N_TODO_OVERFLOW,
            BD_LINK,
        )
    }
}

/// Keep a promoted closure on its capability-local mutable list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_record_mutable(
    gc_thread: *mut u8,
    closure: *mut u8,
    generation: u32,
) {
    unsafe {
        let lists: *mut *mut u8 = read(gc_thread, GCT_MUT_LISTS);
        let slot = lists.add(generation as usize);
        let mut descriptor = slot.read();
        if descriptor.is_null() {
            barf(c"native GC mutable list is missing".as_ptr());
        }
        let mut free: *mut usize = read(descriptor, BD_FREE);
        let start: *mut usize = read(descriptor, BD_START);
        if free >= start.add(BLOCK_WORDS) {
            let next = allocGroupOnNode(0, 1);
            write(next, BD_LINK, descriptor);
            descriptor = next;
            slot.write(next);
            free = read(descriptor, BD_FREE);
        }
        free.write(closure.addr());
        write(descriptor, BD_FREE, free.add(1));
    }
}
