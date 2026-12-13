#![no_std]
#![cfg(not(ghc_rts_profiling))]

#[cfg(ghc_rts_threaded)]
use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU16, Ordering};

include!(env!("COMPACT_ALLOC_NATIVE_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = core::mem::size_of::<usize>();
const MAX_GROUP_BLOCKS: usize = i32::MAX as usize;

unsafe extern "C" {
    static RtsFlags: u8;
    static g0: Ptr;
    static mblock_address_space: u8;
    #[cfg(ghc_rts_threaded)]
    static mut sm_mutex: u8;
    static stg_COMPACT_NFDATA_CLEAN_info: u8;
    static stg_COMPACT_NFDATA_DIRTY_info: u8;
    fn allocGroup(blocks: usize) -> Ptr;
    fn exitHeapOverflow() -> !;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn barf(format: *const c_char, ...) -> !;
    fn insertHashTable(table: Ptr, key: usize, value: Ptr);
    fn recordClosureMutated(cap: Ptr, closure: Ptr);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: Ptr, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn descriptor_for(pointer: *const u8) -> Ptr {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn sm_lock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_lock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"compact allocation: SM lock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn sm_unlock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"compact allocation: SM unlock failed".as_ptr()) }
    }
}

#[inline]
unsafe fn init_descriptor(descriptor: Ptr, generation: Ptr) {
    unsafe {
        let number = read::<u32>(generation, GEN_NO) as u16;
        AtomicPtr::from_ptr(descriptor.add(BD_GEN).cast()).store(generation, Ordering::Relaxed);
        AtomicU16::from_ptr(descriptor.add(BD_GEN_NO).cast()).store(number, Ordering::Relaxed);
        AtomicU16::from_ptr(descriptor.add(BD_DEST_NO).cast()).store(number, Ordering::Relaxed);
    }
}

#[inline]
unsafe fn link_onto(descriptor: Ptr, list: *mut Ptr) {
    unsafe {
        let old = list.read();
        write(descriptor, BD_LINK, old);
        write(descriptor, BD_BACK, ptr::null_mut::<u8>());
        if !old.is_null() {
            write(old, BD_BACK, descriptor);
        }
        list.write(descriptor);
    }
}

#[inline]
fn round_block(bytes: usize) -> usize {
    bytes.wrapping_add(BLOCK_BYTES - 1) & !(BLOCK_BYTES - 1)
}

#[inline]
unsafe fn add_words(base: Ptr, offset: usize, words: usize) {
    unsafe {
        let field = base.add(offset).cast::<usize>();
        field.write(field.read().wrapping_add(words));
    }
}

// Note [Compact block accounting]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Link only the first block of a new compact or import into a generation list.
// Count every appended block in the same generation. Set the descriptor flags
// of all blocks in the group so that a pointer into any block finds its owner.

unsafe fn allocate_block_internal(
    cap: Ptr,
    bytes: usize,
    first: Ptr,
    import: bool,
    import_new: bool,
) -> Ptr {
    unsafe {
        let count = bytes / BLOCK_BYTES;
        let max_heap = read::<u32>(&raw const RtsFlags, FLAGS_MAX_HEAP) as usize;
        if (max_heap > 0 && count >= max_heap) || count >= MAX_GROUP_BLOCKS {
            exitHeapOverflow();
        }
        let generation = if first.is_null() {
            g0
        } else {
            read::<Ptr>(descriptor_for(first), BD_GEN)
        };
        sm_lock();
        let descriptor = allocGroup(count);
        if import {
            if import_new {
                link_onto(descriptor, g0.add(GEN_IMPORT_BLOCKS).cast());
            }
            add_words(
                g0,
                GEN_N_IMPORT_BLOCKS,
                read::<u32>(descriptor, BD_BLOCKS) as usize,
            );
            add_words(g0, GEN_NEW_LARGE_WORDS, bytes / WORD_BYTES);
        } else if first.is_null() {
            link_onto(descriptor, g0.add(GEN_COMPACT_OBJECTS).cast());
            add_words(
                g0,
                GEN_N_COMPACT_BLOCKS,
                read::<u32>(descriptor, BD_BLOCKS) as usize,
            );
            add_words(g0, GEN_NEW_LARGE_WORDS, bytes / WORD_BYTES);
        } else {
            add_words(
                generation,
                GEN_N_COMPACT_BLOCKS,
                read::<u32>(descriptor, BD_BLOCKS) as usize,
            );
            if generation == g0 {
                add_words(g0, GEN_NEW_LARGE_WORDS, bytes / WORD_BYTES);
            }
        }
        sm_unlock();

        add_words(cap, CAP_TOTAL_ALLOCATED, bytes / WORD_BYTES);
        let block = read::<Ptr>(descriptor, BD_START);
        write(block, COMPACT_BLOCK_SELF, block);
        write(block, COMPACT_BLOCK_NEXT, ptr::null_mut::<u8>());
        init_descriptor(descriptor, generation);
        write(descriptor, BD_FLAGS, BF_COMPACT_VALUE as u16);
        for index in 1..count {
            let following = descriptor.add(index * BDESCR_BYTES);
            init_descriptor(following, generation);
            write(following, BD_LINK, descriptor);
            write(following, BD_BLOCKS, 0u32);
            write(following, BD_FLAGS, BF_COMPACT_VALUE as u16);
        }
        block
    }
}

#[inline]
unsafe fn append_block(cap: Ptr, compact: Ptr, bytes: usize) -> Ptr {
    unsafe {
        let first = compact.sub(COMPACT_BLOCK_BYTES);
        let block = allocate_block_internal(cap, bytes, first, false, false);
        write(block, COMPACT_BLOCK_OWNER, compact);
        let last = read::<Ptr>(compact, COMPACT_LAST);
        write(last, COMPACT_BLOCK_NEXT, block);
        write(compact, COMPACT_LAST, block);
        let descriptor = descriptor_for(block);
        write(descriptor, BD_FREE, block.add(COMPACT_BLOCK_BYTES));
        add_words(
            compact,
            COMPACT_TOTAL_WORDS,
            read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_WORDS,
        );
        block
    }
}

/// Allocate a compact region and its first block.
///
/// # Safety
///
/// `cap` must be the current capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactNew(cap: Ptr, size: usize) -> Ptr {
    unsafe {
        let bytes = round_block(
            size.saturating_add(COMPACT_BYTES + COMPACT_BLOCK_BYTES)
                .min(BLOCK_BYTES * BLOCKS_PER_MBLOCK_VALUE),
        );
        let block = allocate_block_internal(cap, bytes, ptr::null_mut(), false, false);
        let compact = block.add(COMPACT_BLOCK_BYTES);
        write(
            compact,
            0,
            (&raw const stg_COMPACT_NFDATA_CLEAN_info).cast::<u8>(),
        );
        write(compact, COMPACT_AUTO_BLOCK_WORDS, bytes / WORD_BYTES);
        write(compact, COMPACT_NURSERY, block);
        write(compact, COMPACT_LAST, block);
        write(compact, COMPACT_HASH, ptr::null_mut::<u8>());
        write(compact, COMPACT_LINK, ptr::null_mut::<u8>());
        write(block, COMPACT_BLOCK_OWNER, compact);
        let descriptor = descriptor_for(block);
        let free = compact.add(COMPACT_BYTES);
        write(descriptor, BD_FREE, free);
        write(compact, COMPACT_HP, free);
        write(
            compact,
            COMPACT_HP_LIM,
            read::<Ptr>(descriptor, BD_START)
                .add(read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_BYTES),
        );
        write(
            compact,
            COMPACT_TOTAL_WORDS,
            read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_WORDS,
        );
        compact
    }
}

/// Append a new block and set the size of automatic compact blocks.
///
/// # Safety
///
/// `cap` must be current and `compact` must be a live compact region.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactResize(cap: Ptr, compact: Ptr, size: usize) {
    unsafe {
        let bytes = round_block(
            size.saturating_add(COMPACT_BLOCK_BYTES)
                .min(BLOCK_BYTES * BLOCKS_PER_MBLOCK_VALUE),
        );
        write(compact, COMPACT_AUTO_BLOCK_WORDS, bytes / WORD_BYTES);
        append_block(cap, compact, bytes);
    }
}

/// Allocate a block for a compact import.
///
/// # Safety
///
/// `cap` must be current. `previous` must be null or a live import block.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn compactAllocateBlock(cap: Ptr, size: usize, previous: Ptr) -> Ptr {
    unsafe {
        let bytes = round_block(size);
        let block = allocate_block_internal(cap, bytes, ptr::null_mut(), true, previous.is_null());
        if !previous.is_null() {
            write(previous, COMPACT_BLOCK_NEXT, block);
        }
        let descriptor = descriptor_for(block);
        write(
            descriptor,
            BD_FREE,
            read::<Ptr>(descriptor, BD_START).add(size),
        );
        block
    }
}

#[inline]
unsafe fn has_room(descriptor: Ptr, words: usize) -> bool {
    unsafe {
        let start = read::<Ptr>(descriptor, BD_START).addr();
        let free = read::<Ptr>(descriptor, BD_FREE).addr();
        let blocks = read::<u32>(descriptor, BD_BLOCKS) as usize;
        free < start + BLOCK_BYTES * BLOCKS_PER_MBLOCK_VALUE
            && free + words * WORD_BYTES <= start + BLOCK_BYTES * blocks
    }
}

#[inline]
unsafe fn block_full(block: Ptr) -> bool {
    unsafe { !has_room(descriptor_for(block), 7) }
}

/// Allocate words inside a compact region.
///
/// # Safety
///
/// `cap` must be current. `compact` must be live and own its nursery.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateForCompact(cap: Ptr, compact: Ptr, words: usize) -> Ptr {
    unsafe {
        loop {
            let hp = read::<Ptr>(compact, COMPACT_HP);
            let hp_limit = read::<Ptr>(compact, COMPACT_HP_LIM);
            if hp.addr() + words * WORD_BYTES < hp_limit.addr() {
                let next = hp.add(words * WORD_BYTES);
                write(compact, COMPACT_HP, next);
                return hp;
            }
            let nursery = read::<Ptr>(compact, COMPACT_NURSERY);
            write(descriptor_for(nursery), BD_FREE, hp);
            if block_full(nursery) {
                let mut next = read::<Ptr>(nursery, COMPACT_BLOCK_NEXT);
                while !next.is_null() && block_full(next) {
                    next = read::<Ptr>(next, COMPACT_BLOCK_NEXT);
                }
                if next.is_null() {
                    next = append_block(
                        cap,
                        compact,
                        read::<usize>(compact, COMPACT_AUTO_BLOCK_WORDS) * WORD_BYTES,
                    );
                }
                write(compact, COMPACT_NURSERY, next);
                let descriptor = descriptor_for(next);
                write(compact, COMPACT_HP, read::<Ptr>(descriptor, BD_FREE));
                write(
                    compact,
                    COMPACT_HP_LIM,
                    read::<Ptr>(descriptor, BD_START)
                        .add(read::<u32>(descriptor, BD_BLOCKS) as usize * BLOCK_BYTES),
                );
                continue;
            }
            let mut next = read::<Ptr>(nursery, COMPACT_BLOCK_NEXT);
            while !next.is_null() {
                let descriptor = descriptor_for(next);
                if has_room(descriptor, words) {
                    let free = read::<Ptr>(descriptor, BD_FREE);
                    write(descriptor, BD_FREE, free.add(words * WORD_BYTES));
                    return free;
                }
                next = read::<Ptr>(next, COMPACT_BLOCK_NEXT);
            }
            let bytes = (read::<usize>(compact, COMPACT_AUTO_BLOCK_WORDS) * WORD_BYTES)
                .max(round_block(words * WORD_BYTES + COMPACT_BLOCK_BYTES));
            let block = append_block(cap, compact, bytes);
            let descriptor = descriptor_for(block);
            let free = read::<Ptr>(descriptor, BD_FREE);
            write(descriptor, BD_FREE, free.add(words * WORD_BYTES));
            return free;
        }
    }
}

/// Report where a closure lies relative to a compact region.
///
/// # Safety
///
/// `compact` must be live and `object` must be a valid closure pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shouldCompact(compact: Ptr, object: Ptr) -> usize {
    unsafe {
        let range = &raw const mblock_address_space;
        let begin = read::<usize>(range, HEAP_RANGE_BEGIN);
        let end = read::<usize>(range, HEAP_RANGE_END);
        if object.addr() < begin || object.addr() >= end {
            return SHOULD_STATIC;
        }
        let descriptor = descriptor_for(object);
        let flags =
            AtomicU16::from_ptr(descriptor.add(BD_FLAGS).cast()).load(Ordering::Acquire) as usize;
        if flags & BF_PINNED_VALUE != 0 {
            return SHOULD_PINNED;
        }
        if flags & BF_COMPACT_VALUE != 0 {
            let head = if read::<u32>(descriptor, BD_BLOCKS) == 0 {
                read::<Ptr>(descriptor, BD_LINK)
            } else {
                descriptor
            };
            let block = read::<Ptr>(head, BD_START);
            if read::<Ptr>(block, COMPACT_BLOCK_OWNER) == compact {
                return SHOULD_IN_CNF;
            }
        }
        SHOULD_NOT_IN_CNF
    }
}

/// Record the address of a copied closure in a compact hash table.
///
/// # Safety
///
/// `compact` must have a live hash table. `cap` must be the current capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn insertCompactHash(cap: Ptr, compact: Ptr, source: Ptr, target: Ptr) {
    unsafe {
        let hash = read::<Ptr>(compact, COMPACT_HASH);
        insertHashTable(hash, source.addr(), target);
        let clean = (&raw const stg_COMPACT_NFDATA_CLEAN_info).cast_mut();
        if read::<Ptr>(compact, 0) == clean {
            write(
                compact,
                0,
                (&raw const stg_COMPACT_NFDATA_DIRTY_info).cast_mut(),
            );
            recordClosureMutated(cap, compact);
        }
    }
}
