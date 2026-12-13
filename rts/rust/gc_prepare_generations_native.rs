#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("GC_PREPARE_GENERATIONS_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut gc_threads: *mut *mut u8;
    static mut oldest_gen: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    fn barf(format: *const c_char, ...) -> !;
    fn allocBlockOnNode(node: u32) -> *mut c_void;
    fn allocGroup(blocks: usize) -> *mut c_void;
    fn freeGroup(descriptor: *mut c_void);
    fn alloc_todo_block(workspace: *mut u8, size_words: u32) -> *mut usize;
    fn memset(address: *mut c_void, byte: i32, length: usize) -> *mut c_void;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn capability_at(index: usize) -> *mut u8 {
    unsafe { capabilities.add(index).read() }
}

unsafe fn workspace_at(index: usize, generation: usize) -> *mut u8 {
    unsafe {
        gc_threads
            .add(index)
            .read()
            .add(GCT_GENS + generation * WORKSPACE_BYTES)
    }
}

unsafe fn free_chain(mut block: *mut u8) {
    unsafe {
        while !block.is_null() {
            let next = read::<*mut u8>(block, BDESC_LINK);
            freeGroup(block.cast());
            block = next;
        }
    }
}

unsafe fn stash_mut_list(capability: *mut u8, generation: usize) {
    unsafe {
        let current = read::<*mut *mut u8>(capability, CAP_MUT_LISTS);
        let saved = read::<*mut *mut u8>(capability, CAP_SAVED_MUT_LISTS);
        let slot = current.add(generation);
        saved.add(generation).write(slot.read());
        let fresh = allocBlockOnNode(0).cast::<u8>();
        AtomicPtr::from_ptr(slot).store(fresh, Ordering::Release);
    }
}

unsafe fn clear_evacuated(mut block: *mut u8) {
    unsafe {
        while !block.is_null() {
            let flags = read::<u16>(block, BDESC_FLAGS);
            write(block, BDESC_FLAGS, flags & !(BF_EVACUATED_VALUE as u16));
            block = read::<*mut u8>(block, BDESC_LINK);
        }
    }
}

unsafe fn prepare_bitmap(generation: *mut u8) {
    unsafe {
        if read::<i32>(generation, GEN_MARK) == 0 {
            return;
        }
        let old_blocks = read::<usize>(generation, GEN_N_OLD_BLOCKS);
        let bytes = old_blocks
            .checked_mul(BLOCK_BYTES)
            .map(|n| n / usize::BITS as usize)
            .unwrap_or_else(|| barf(c"native GC: bitmap size overflow".as_ptr()));
        if bytes == 0 {
            return;
        }
        let blocks = bytes.div_ceil(BLOCK_BYTES);
        let descriptor = allocGroup(blocks).cast::<u8>();
        write(generation, GEN_BITMAP, descriptor);
        let start = read::<*mut usize>(descriptor, BDESC_START);
        memset(start.cast(), 0, bytes);
        let mut bitmap = start;
        let mut block = read::<*mut u8>(generation, GEN_OLD_BLOCKS);
        while !block.is_null() {
            write(block, BDESC_BITMAP, bitmap);
            bitmap = bitmap.add(BLOCK_WORDS / usize::BITS as usize);
            let mut flags = read::<u16>(block, BDESC_FLAGS);
            if flags as usize & BF_FRAGMENTED_VALUE == 0 {
                flags |= BF_MARKED_VALUE as u16;
            }
            flags &= !(BF_SWEPT_VALUE as u16);
            write(block, BDESC_FLAGS, flags);
            block = read::<*mut u8>(block, BDESC_LINK);
        }
    }
}

// Note [Native generation preparation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A collected generation moves its old blocks to from-space before roots are
// evacuated. A generation not collected saves its mutable list as roots. Each
// capability receives a fresh mutable-list block for writes after the GC.

/// Prepare a collected generation and its GC workspaces.
///
/// # Safety
///
/// The collector owns all capabilities and the storage lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_prepare_collected_generation(generation: *mut u8) {
    unsafe {
        let index = read::<u32>(generation, GEN_NO) as usize;
        let nonmoving_oldest = ptr::addr_of!(RtsFlags)
            .add(FLAGS_NONMOVING)
            .cast::<bool>()
            .read()
            && generation == oldest_gen;
        let capability_count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        if nonmoving_oldest {
            for cap in 0..capability_count {
                stash_mut_list(capability_at(cap), index);
            }
        } else if index != 0 {
            for cap in 0..capability_count {
                let capability = capability_at(cap);
                let lists = read::<*mut *mut u8>(capability, CAP_MUT_LISTS);
                let slot = lists.add(index);
                free_chain(slot.read());
                slot.write(allocBlockOnNode(0).cast());
            }
        }
        let threads = read::<*mut u8>(generation, GEN_THREADS);
        write(generation, GEN_OLD_THREADS, threads);
        write(
            generation,
            GEN_THREADS,
            ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut(),
        );
        if !nonmoving_oldest {
            write(
                generation,
                GEN_OLD_BLOCKS,
                read::<*mut u8>(generation, GEN_BLOCKS),
            );
            write(
                generation,
                GEN_N_OLD_BLOCKS,
                read::<usize>(generation, GEN_N_BLOCKS),
            );
            write(generation, GEN_BLOCKS, ptr::null_mut::<u8>());
            write(generation, GEN_N_BLOCKS, 0usize);
            write(generation, GEN_N_WORDS, 0usize);
            write(generation, GEN_LIVE_ESTIMATE, 0usize);
        }
        if !read::<*mut u8>(generation, GEN_SCAVENGED_LARGE).is_null()
            || read::<usize>(generation, GEN_N_SCAVENGED_LARGE) != 0
            || !read::<*mut u8>(generation, GEN_LIVE_COMPACT).is_null()
            || read::<usize>(generation, GEN_N_LIVE_COMPACT) != 0
        {
            barf(c"native GC: generation work lists not empty".as_ptr());
        }
        for cap in 0..capability_count {
            let workspace = workspace_at(cap, index);
            let mut block = read::<*mut u8>(workspace, WS_PART_LIST);
            while !block.is_null() {
                let next = read::<*mut u8>(block, BDESC_LINK);
                write(
                    block,
                    BDESC_LINK,
                    read::<*mut u8>(generation, GEN_OLD_BLOCKS),
                );
                write(generation, GEN_OLD_BLOCKS, block);
                let old = read::<usize>(generation, GEN_N_OLD_BLOCKS);
                write(
                    generation,
                    GEN_N_OLD_BLOCKS,
                    old.wrapping_add(read::<u32>(block, BDESC_BLOCKS) as usize),
                );
                block = next;
            }
            write(workspace, WS_PART_LIST, ptr::null_mut::<u8>());
            write(workspace, WS_N_PART_BLOCKS, 0usize);
            write(workspace, WS_N_PART_WORDS, 0usize);
            if !read::<*mut u8>(workspace, WS_SCAVD_LIST).is_null() {
                barf(c"native GC: scanned workspace not empty".as_ptr());
            }
            let todo = read::<*mut u8>(workspace, WS_TODO_BD);
            if todo.is_null() {
                barf(c"native GC: missing to-do block".as_ptr());
            }
            let todo_free = read::<*mut usize>(workspace, WS_TODO_FREE);
            if todo_free != read::<*mut usize>(todo, BDESC_START) {
                write(todo, BDESC_FREE, todo_free);
                write(
                    todo,
                    BDESC_LINK,
                    read::<*mut u8>(generation, GEN_OLD_BLOCKS),
                );
                write(generation, GEN_OLD_BLOCKS, todo);
                let old = read::<usize>(generation, GEN_N_OLD_BLOCKS);
                write(
                    generation,
                    GEN_N_OLD_BLOCKS,
                    old.wrapping_add(read::<u32>(todo, BDESC_BLOCKS) as usize),
                );
                alloc_todo_block(workspace, 0);
            }
        }
        clear_evacuated(read::<*mut u8>(generation, GEN_OLD_BLOCKS));
        clear_evacuated(read::<*mut u8>(generation, GEN_LARGE_OBJECTS));
        clear_evacuated(read::<*mut u8>(generation, GEN_COMPACT_OBJECTS));
        prepare_bitmap(generation);
    }
}

/// Save one uncollected generation's mutable lists as GC roots.
///
/// # Safety
///
/// The collector owns all capabilities and the storage lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_prepare_uncollected_generation(generation: *mut u8) {
    unsafe {
        let index = read::<u32>(generation, GEN_NO) as usize;
        if index == 0 {
            barf(c"native GC: generation zero cannot remain uncollected".as_ptr());
        }
        let count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        for cap in 0..count {
            stash_mut_list(capability_at(cap), index);
        }
        if !read::<*mut u8>(generation, GEN_SCAVENGED_LARGE).is_null()
            || read::<usize>(generation, GEN_N_SCAVENGED_LARGE) != 0
        {
            barf(c"native GC: uncollected large-object list not empty".as_ptr());
        }
    }
}
