#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("GC_FINISH_GENERATIONS_LAYOUT_RS"));

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GcConfig {
    collect_gen: u32,
    do_heap_census: bool,
    overflow_gc: bool,
    deadlock_detect: bool,
    nonconcurrent: bool,
    parallel: bool,
}
const _: [(); GC_CONFIG_SIZE] = [(); size_of::<GcConfig>()];

#[unsafe(no_mangle)]
pub static mut ghc_rust_gc_live_words: usize = 0;
#[unsafe(no_mangle)]
pub static mut ghc_rust_gc_live_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut ghc_rust_gc_copied_words: usize = 0;

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static mut gc_threads: *mut *mut u8;
    static mut mark_stack_top_bd: *mut u8;
    static mut mark_stack_bd: *mut u8;
    static mut mark_sp: *mut usize;
    static N: u32;
    static major_gc: bool;
    fn barf(format: *const c_char, ...) -> !;
    fn freeGroup(descriptor: *mut c_void);
    fn compactFree(owner: *mut u8);
    fn resetNurseries();
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_flush_upd_rem_set(capability: *mut u8);
    #[cfg(ghc_rts_threaded)]
    fn ghc_rust_gc_finish_nonmoving(
        config: GcConfig,
        cap: *mut u8,
        gct: *mut u8,
        dead: *mut *mut u8,
        resurrected: *mut *mut u8,
        live_words: *mut usize,
        live_blocks: *mut usize,
    );
    fn ghc_rust_gc_resize_generations();
    fn ghc_rust_gc_resize_nursery();
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}
#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn occupied(mut block: *mut u8) -> usize {
    unsafe {
        let mut words = 0usize;
        while !block.is_null() {
            let start = read::<*mut usize>(block, BDESC_START);
            let free = read::<*mut usize>(block, BDESC_FREE);
            let bytes = free
                .addr()
                .checked_sub(start.addr())
                .unwrap_or_else(|| barf(c"native GC: invalid block free pointer".as_ptr()));
            words = words.wrapping_add(bytes / size_of::<usize>());
            block = read(block, BDESC_LINK);
        }
        words
    }
}
unsafe fn free_chain(mut block: *mut u8) {
    unsafe {
        while !block.is_null() {
            let next = read(block, BDESC_LINK);
            freeGroup(block.cast());
            block = next;
        }
    }
}
unsafe fn prepend_double(block: *mut u8, head: *mut *mut u8) {
    unsafe {
        let old = head.read();
        write(block, BDESC_LINK, old);
        write(block, BDESC_BACK, ptr::null_mut::<u8>());
        if !old.is_null() {
            write(old, BDESC_BACK, block);
        }
        head.write(block);
    }
}
unsafe fn finish_collected(generation: *mut u8) {
    unsafe {
        let old = read::<*mut u8>(generation, GEN_OLD_BLOCKS);
        if read::<i32>(generation, GEN_MARK) != 0 {
            let mut retained_head = ptr::null_mut::<u8>();
            let mut retained_tail = ptr::null_mut::<u8>();
            let mut block = old;
            while !block.is_null() {
                let next = read::<*mut u8>(block, BDESC_LINK);
                let mut flags = read::<u16>(block, BDESC_FLAGS);
                if flags as usize & BF_MARKED_VALUE == 0 {
                    freeGroup(block.cast());
                    let count = read::<usize>(generation, GEN_N_OLD_BLOCKS);
                    write(generation, GEN_N_OLD_BLOCKS, count.wrapping_sub(1));
                } else {
                    let start = read::<*mut usize>(block, BDESC_START);
                    let free = read::<*mut usize>(block, BDESC_FREE);
                    let bytes = free
                        .addr()
                        .checked_sub(start.addr())
                        .unwrap_or_else(|| barf(c"native GC: invalid marked block".as_ptr()));
                    let count = read::<usize>(generation, GEN_N_WORDS);
                    write(
                        generation,
                        GEN_N_WORDS,
                        count.wrapping_add(bytes / size_of::<usize>()),
                    );
                    flags = (flags & !(BF_MARKED_VALUE as u16)) | BF_EVACUATED_VALUE as u16;
                    write(block, BDESC_FLAGS, flags);
                    if retained_head.is_null() {
                        retained_head = block;
                    } else {
                        write(retained_tail, BDESC_LINK, block);
                    }
                    retained_tail = block;
                }
                block = next;
            }
            if !retained_tail.is_null() {
                write(
                    retained_tail,
                    BDESC_LINK,
                    read::<*mut u8>(generation, GEN_BLOCKS),
                );
                write(generation, GEN_BLOCKS, retained_head);
            }
            let old_count = read::<usize>(generation, GEN_N_OLD_BLOCKS);
            let count = read::<usize>(generation, GEN_N_BLOCKS);
            write(generation, GEN_N_BLOCKS, count.wrapping_add(old_count));
        } else {
            free_chain(old);
        }
        write(generation, GEN_OLD_BLOCKS, ptr::null_mut::<u8>());
        write(generation, GEN_N_OLD_BLOCKS, 0usize);

        free_chain(read::<*mut u8>(generation, GEN_LARGE_OBJECTS));
        let large = read::<*mut u8>(generation, GEN_SCAVENGED_LARGE);
        write(generation, GEN_LARGE_OBJECTS, large);
        write(
            generation,
            GEN_N_LARGE_BLOCKS,
            read::<usize>(generation, GEN_N_SCAVENGED_LARGE),
        );
        write(generation, GEN_N_LARGE_WORDS, occupied(large));
        write(generation, GEN_N_NEW_LARGE_WORDS, 0usize);

        let mut compact = read::<*mut u8>(generation, GEN_COMPACT_OBJECTS);
        while !compact.is_null() {
            let next = read::<*mut u8>(compact, BDESC_LINK);
            let start = read::<*mut u8>(compact, BDESC_START);
            compactFree(read(start, COMPACT_BLOCK_OWNER));
            compact = next;
        }
        write(
            generation,
            GEN_COMPACT_OBJECTS,
            read::<*mut u8>(generation, GEN_LIVE_COMPACT),
        );
        write(
            generation,
            GEN_N_COMPACT_BLOCKS,
            read::<usize>(generation, GEN_N_LIVE_COMPACT),
        );
    }
}
unsafe fn finish_uncollected(generation: *mut u8) {
    unsafe {
        let mut large = read::<*mut u8>(generation, GEN_SCAVENGED_LARGE);
        while !large.is_null() {
            let next = read::<*mut u8>(large, BDESC_LINK);
            prepend_double(large, generation.add(GEN_LARGE_OBJECTS).cast());
            let start = read::<*mut usize>(large, BDESC_START);
            let free = read::<*mut usize>(large, BDESC_FREE);
            let bytes = free
                .addr()
                .checked_sub(start.addr())
                .unwrap_or_else(|| barf(c"native GC: invalid large block".as_ptr()));
            let old = read::<usize>(generation, GEN_N_LARGE_WORDS);
            write(
                generation,
                GEN_N_LARGE_WORDS,
                old.wrapping_add(bytes / size_of::<usize>()),
            );
            large = next;
        }
        let mut compact = read::<*mut u8>(generation, GEN_LIVE_COMPACT);
        while !compact.is_null() {
            let next = read::<*mut u8>(compact, BDESC_LINK);
            prepend_double(compact, generation.add(GEN_COMPACT_OBJECTS).cast());
            compact = next;
        }
        let old_large = read::<usize>(generation, GEN_N_LARGE_BLOCKS);
        let new_large = read::<usize>(generation, GEN_N_SCAVENGED_LARGE);
        write(
            generation,
            GEN_N_LARGE_BLOCKS,
            old_large.wrapping_add(new_large),
        );
        let old_compact = read::<usize>(generation, GEN_N_COMPACT_BLOCKS);
        let new_compact = read::<usize>(generation, GEN_N_LIVE_COMPACT);
        write(
            generation,
            GEN_N_COMPACT_BLOCKS,
            old_compact.wrapping_add(new_compact),
        );
    }
}

// Note [Native generation finalization]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A collected generation frees from-space and installs the scavenged lists.
// An older generation keeps its blocks and appends promoted large objects.
// Clear temporary work lists before the next collection.

/// Complete generation lists and release temporary GC blocks.
///
/// # Safety
///
/// The collector owns all generations, capabilities, and workspaces.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_finish_generations(
    config: GcConfig,
    cap: *mut u8,
    gct: *mut u8,
    dead: *mut *mut u8,
    resurrected: *mut *mut u8,
) {
    unsafe {
        let count = ptr::addr_of!(RtsFlags)
            .add(FLAGS_GENERATIONS)
            .cast::<u32>()
            .read() as usize;
        let nonmoving = ptr::addr_of!(RtsFlags)
            .add(FLAGS_NONMOVING)
            .cast::<bool>()
            .read();
        let cap_count = n_capabilities as usize;
        let mut copied = read::<usize>(gct, GCT_COPIED);
        let mut live_words = 0usize;
        let mut live_blocks = 0usize;
        for index in 0..count {
            let generation = generations.add(index * GEN_BYTES);
            if index == N as usize {
                let collections = read::<u32>(generation, GEN_COLLECTIONS);
                write(generation, GEN_COLLECTIONS, collections.wrapping_add(1));
            }
            if index > 0 {
                for cap_index in 0..cap_count {
                    let capability = capabilities.add(cap_index).read();
                    let lists = read::<*mut *mut u8>(capability, CAP_MUT_LISTS);
                    copied = copied.wrapping_add(occupied(lists.add(index).read()));
                }
            }
            if index <= N as usize && !(nonmoving && generation == oldest_gen) {
                finish_collected(generation);
            } else {
                finish_uncollected(generation);
            }
            write(generation, GEN_SCAVENGED_LARGE, ptr::null_mut::<u8>());
            write(generation, GEN_N_SCAVENGED_LARGE, 0usize);
            write(generation, GEN_LIVE_COMPACT, ptr::null_mut::<u8>());
            write(generation, GEN_N_LIVE_COMPACT, 0usize);

            let copied_words = if nonmoving && generation == oldest_gen {
                0
            } else {
                let estimate = read::<usize>(generation, GEN_LIVE_ESTIMATE);
                if estimate != 0 {
                    estimate
                } else {
                    read::<usize>(generation, GEN_N_WORDS)
                }
            };
            live_words = live_words
                .wrapping_add(copied_words)
                .wrapping_add(read::<usize>(generation, GEN_N_LARGE_WORDS))
                .wrapping_add(read::<usize>(generation, GEN_N_COMPACT_BLOCKS) * BLOCK_WORDS);
            live_blocks = live_blocks
                .wrapping_add(read::<usize>(generation, GEN_N_BLOCKS))
                .wrapping_add(read::<usize>(generation, GEN_N_LARGE_BLOCKS))
                .wrapping_add(read::<usize>(generation, GEN_N_COMPACT_BLOCKS));
            for cap_index in 0..cap_count {
                let thread = gc_threads.add(cap_index).read();
                let workspace = thread.add(GCT_GENS + index * WORKSPACE_BYTES);
                let todo = read::<*mut u8>(workspace, WS_TODO_BD);
                if !todo.is_null() {
                    live_words = live_words.wrapping_add(occupied(todo));
                    live_blocks =
                        live_blocks.wrapping_add(read::<u32>(todo, BDESC_BLOCKS) as usize);
                }
                live_words = live_words
                    .wrapping_add(read::<usize>(workspace, WS_N_PART_WORDS))
                    .wrapping_add(read::<usize>(workspace, WS_N_SCAVD_WORDS));
                live_blocks = live_blocks
                    .wrapping_add(read::<usize>(workspace, WS_N_PART_BLOCKS))
                    .wrapping_add(read::<usize>(workspace, WS_N_SCAVD_BLOCKS));
            }
        }
        #[cfg(ghc_rts_threaded)]
        if nonmoving {
            for index in 0..cap_count {
                ghc_rust_gc_flush_upd_rem_set(capabilities.add(index).read());
            }
            if AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed) {
                ghc_rust_gc_finish_nonmoving(
                    config,
                    cap,
                    gct,
                    dead,
                    resurrected,
                    &raw mut live_words,
                    &raw mut live_blocks,
                );
            }
        }
        ghc_rust_gc_live_words = live_words;
        ghc_rust_gc_live_blocks = live_blocks;
        ghc_rust_gc_copied_words = copied;
        if !nonmoving
            && AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed)
            && count > 1
        {
            ghc_rust_gc_resize_generations();
        }
        if !mark_stack_top_bd.is_null() {
            free_chain(mark_stack_top_bd);
            mark_stack_top_bd = ptr::null_mut();
            mark_stack_bd = ptr::null_mut();
            mark_sp = ptr::null_mut();
        }
        for index in 0..=N as usize {
            let generation = generations.add(index * GEN_BYTES);
            let bitmap = read::<*mut u8>(generation, GEN_BITMAP);
            if !bitmap.is_null() {
                freeGroup(bitmap.cast());
                write(generation, GEN_BITMAP, ptr::null_mut::<u8>());
            }
        }
        ghc_rust_gc_resize_nursery();
        resetNurseries();
    }
}
