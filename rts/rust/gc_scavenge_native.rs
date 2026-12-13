#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

include!(env!("GC_SCAVENGE_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static major_gc: bool;
    static static_flag: u32;
    static mut mark_stack_bd: *mut u8;
    static mut mark_sp: *mut usize;
    static mut gc_running_threads: usize;
    fn barf(format: *const c_char, ...) -> !;
    fn grab_local_todo_block(workspace: *mut u8) -> *mut u8;

    // These functions scan the closure classes in each work source.
    fn ghc_rust_gc_scavenge_static(gct: *mut u8);
    fn ghc_rust_gc_scavenge_mark_stack(gct: *mut u8);
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_scavenge_nonmoving_segment(gct: *mut u8, workspace: *mut u8);
    fn ghc_rust_gc_scavenge_block(gct: *mut u8, block: *mut u8);
    fn ghc_rust_gc_scavenge_large(gct: *mut u8, workspace: *mut u8);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn workspace(gct: *mut u8, index: usize) -> *mut u8 {
    unsafe { gct.add(GCT_GENS + index * WORKSPACE_BYTES) }
}

/// Move completed scavenge blocks into their generations.
///
/// # Safety
///
/// `gct` is the only active GC thread. The collector holds the storage lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_collect_gct_blocks(gct: *mut u8) {
    unsafe {
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        for index in 0..count {
            let ws = workspace(gct, index);
            let list = read::<*mut u8>(ws, WS_SCAVD_LIST);
            if list.is_null() {
                continue;
            }
            let generation = read::<*mut u8>(ws, WS_GEN);
            let mut last = list;
            while !read::<*mut u8>(last, BDESC_LINK).is_null() {
                last = read(last, BDESC_LINK);
            }
            write(last, BDESC_LINK, read::<*mut u8>(generation, GEN_BLOCKS));
            write(generation, GEN_BLOCKS, list);
            let blocks = read::<usize>(generation, GEN_N_BLOCKS);
            let words = read::<usize>(generation, GEN_N_WORDS);
            write(
                generation,
                GEN_N_BLOCKS,
                blocks.wrapping_add(read::<usize>(ws, WS_N_SCAVD_BLOCKS)),
            );
            write(
                generation,
                GEN_N_WORDS,
                words.wrapping_add(read::<usize>(ws, WS_N_SCAVD_WORDS)),
            );
            write(ws, WS_SCAVD_LIST, ptr::null_mut::<u8>());
            write(ws, WS_N_SCAVD_BLOCKS, 0usize);
            write(ws, WS_N_SCAVD_WORDS, 0usize);
        }
    }
}

// Note [Sequential scavenge work order]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Visit static and mark-stack roots before queued heap blocks. Scan full
// blocks before local fragments. Repeat until each source has no work.

/// Scan all available work for one sequential GC thread.
///
/// # Safety
///
/// `gct` must own its generation workspaces and copied heap blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_until_done(gct: *mut u8) {
    unsafe {
        loop {
            let mut mark_work = false;
            let static_objects = read::<*mut u8>(gct, GCT_STATIC_OBJECTS);
            if AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed)
                && static_objects.addr() != static_flag as usize
            {
                ghc_rust_gc_scavenge_static(gct);
            }
            let mark_block = mark_stack_bd;
            if !mark_block.is_null()
                && !((mark_sp.addr() & BLOCK_MASK_VALUE) == 0
                    && read::<*mut u8>(mark_block, BDESC_LINK).is_null())
            {
                ghc_rust_gc_scavenge_mark_stack(gct);
                mark_work = true;
            }
            if ghc_rust_gc_scavenge_find_work(gct) || mark_work {
                continue;
            }
            break;
        }
        ghc_rust_gc_collect_gct_blocks(gct);
        let previous =
            AtomicUsize::from_ptr(&raw mut gc_running_threads).fetch_sub(1, Ordering::SeqCst);
        if previous != 1 {
            barf(c"native GC: sequential scavenge count is invalid".as_ptr());
        }
    }
}

/// Drain every nonempty generation workspace.
///
/// # Safety
///
/// `gct` must own its workspaces and their to-do blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_find_work(gct: *mut u8) -> bool {
    unsafe {
        let old = read::<usize>(gct, GCT_SCAV_FIND_WORK);
        write(gct, GCT_SCAV_FIND_WORK, old.wrapping_add(1));
        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        let mut did_anything = false;
        loop {
            let mut found = false;
            for index in (0..count).rev() {
                let ws = workspace(gct, index);
                #[cfg(ghc_rts_threaded)]
                let segment = read::<*mut u8>(ws, WS_TODO_SEG);
                #[cfg(ghc_rts_threaded)]
                if segment.addr() != END_NONMOVING_TODO_VALUE {
                    ghc_rust_gc_scavenge_nonmoving_segment(gct, ws);
                    found = true;
                    break;
                }
                write(gct, GCT_SCAN_BD, ptr::null_mut::<u8>());
                let todo = read::<*mut u8>(ws, WS_TODO_BD);
                let scan = read::<*mut usize>(todo, BDESC_SCAN);
                let free = read::<*mut usize>(ws, WS_TODO_FREE);
                if scan < free {
                    ghc_rust_gc_scavenge_block(gct, todo);
                    found = true;
                    break;
                }
                if !read::<*mut u8>(ws, WS_TODO_LARGE_OBJECTS).is_null() {
                    ghc_rust_gc_scavenge_large(gct, ws);
                    found = true;
                    break;
                }
                let block = grab_local_todo_block(ws);
                if !block.is_null() {
                    ghc_rust_gc_scavenge_block(gct, block);
                    found = true;
                    break;
                }
            }
            if !found {
                return did_anything;
            }
            did_anything = true;
        }
    }
}
