#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU8, AtomicU16, Ordering};

include!(env!("GC_FINISH_NONMOVING_LAYOUT_RS"));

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

type RootVisitor = unsafe extern "C" fn(*mut c_void, *mut *mut u8);

#[unsafe(no_mangle)]
pub static mut nonmoving_compact_objects: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_marked_compact_objects: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut n_nonmoving_compact_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut n_nonmoving_marked_compact_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut nonmoving_segment_live_words: usize = 0;

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut nonmovingHeap: u8;
    static mut nonmovingMarkEpoch: u8;
    static mut nonmoving_large_objects: *mut u8;
    static mut n_nonmoving_large_blocks: usize;
    static mut nonmoving_marked_large_objects: *mut u8;
    static mut nonmoving_large_words: usize;
    static mut nonmoving_compact_words: usize;
    static mut current_mark_queue: *mut u8;
    static mut static_flag: u32;
    static mut prev_static_flag: u32;
    fn barf(format: *const c_char, ...) -> !;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn initMarkQueue(queue: *mut u8);
    fn freeMarkQueue(queue: *mut u8);
    fn markCAFs(visitor: RootVisitor, queue: *mut c_void);
    fn markCapability(visitor: RootVisitor, queue: *mut c_void, cap: *mut u8, prune_sparks: bool);
    fn markStablePtrTable(visitor: RootVisitor, queue: *mut c_void);
    fn markQueueAddRoot(queue: *mut u8, slot: *mut *mut u8);
    fn nonmovingSweepLargeObjects();
    fn compactFree(owner: *mut u8);
    fn ghc_rust_gc_resize_generations();
    fn ghc_rust_sweep_segments(head: *mut *mut u8, allocators: *const u8, epoch: u8);

    // These phases still need native providers. Each must preserve its roots.
    fn ghc_rust_nonmoving_prepare_segments();
    fn ghc_rust_nonmoving_prepare_lists(queue: *mut u8, resurrected: *mut u8);
    fn ghc_rust_nonmoving_mark_fixpoint(
        queue: *mut u8,
        dead: *mut *mut u8,
        resurrected: *mut *mut u8,
    );
    fn ghc_rust_nonmoving_sweep_mut_lists();
    fn ghc_rust_nonmoving_sweep_stable_names();
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

unsafe fn prepend(block: *mut u8, head: *mut *mut u8) {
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

unsafe fn count_words(mut block: *mut u8) -> usize {
    let mut total = 0usize;
    unsafe {
        while !block.is_null() {
            let start = read::<*mut usize>(block, BDESC_START);
            let free = read::<*mut usize>(block, BDESC_FREE);
            let bytes = free.addr().checked_sub(start.addr()).unwrap_or_else(|| {
                barf(c"native nonmoving finish: invalid large-object boundary".as_ptr())
            });
            total = total.wrapping_add(bytes / size_of::<usize>());
            block = read(block, BDESC_LINK);
        }
    }
    total
}

unsafe extern "C" fn mark_root(user: *mut c_void, slot: *mut *mut u8) {
    unsafe { markQueueAddRoot(user.cast(), slot) }
}

// Note [Sequential nonmoving mark preparation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The preparatory moving GC has placed promoted large objects on the oldest
// generation's list. Move them to the nonmoving sweep list before roots are
// marked. Clear the old mark bits and advance the epoch once per major GC.

/// Prepare large and compact objects for a nonmoving major collection.
///
/// # Safety
///
/// The caller stops all mutators and owns the oldest generation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_prepare_mark() {
    unsafe {
        prev_static_flag = static_flag;
        static_flag = if static_flag as usize == STATIC_FLAG_A_VALUE {
            STATIC_FLAG_B_VALUE as u32
        } else {
            STATIC_FLAG_A_VALUE as u32
        };
        let epoch = AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch);
        let old = epoch.load(Ordering::Relaxed);
        epoch.store(if old == 1 { 2 } else { 1 }, Ordering::Release);
        let heap = ptr::addr_of_mut!(nonmovingHeap);
        write(heap, HEAP_N_CAPS, n_capabilities);
        if !read::<*mut u8>(heap, HEAP_SWEEP_LIST).is_null() {
            barf(c"native nonmoving finish: previous sweep is incomplete".as_ptr());
        }
        if !read::<*mut u8>(heap, HEAP_ALLOCATORS).is_null() {
            ghc_rust_nonmoving_prepare_segments();
        }
        let mut block = nonmoving_large_objects;
        while !block.is_null() {
            let flags = AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast());
            flags.fetch_and(!(BF_MARKED_VALUE as u16), Ordering::Relaxed);
            block = read(block, BDESC_LINK);
        }
        block = read::<*mut u8>(oldest_gen, GEN_LARGE_OBJECTS);
        while !block.is_null() {
            let next = read::<*mut u8>(block, BDESC_LINK);
            let flags = AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast());
            flags.fetch_or(
                (BF_NONMOVING_SWEEPING_VALUE | BF_NONMOVING_VALUE) as u16,
                Ordering::Relaxed,
            );
            flags.fetch_and(!(BF_MARKED_VALUE as u16), Ordering::Relaxed);
            prepend(block, &raw mut nonmoving_large_objects);
            block = next;
        }
        n_nonmoving_large_blocks =
            n_nonmoving_large_blocks.wrapping_add(read::<usize>(oldest_gen, GEN_N_LARGE_BLOCKS));
        nonmoving_large_words =
            nonmoving_large_words.wrapping_add(read::<usize>(oldest_gen, GEN_N_LARGE_WORDS));
        write(oldest_gen, GEN_LARGE_OBJECTS, ptr::null_mut::<u8>());
        write(oldest_gen, GEN_N_LARGE_BLOCKS, 0usize);
        write(oldest_gen, GEN_N_LARGE_WORDS, 0usize);

        block = nonmoving_compact_objects;
        while !block.is_null() {
            AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast())
                .fetch_and(!(BF_MARKED_VALUE as u16), Ordering::Relaxed);
            block = read(block, BDESC_LINK);
        }
        block = read::<*mut u8>(oldest_gen, GEN_COMPACT_OBJECTS);
        while !block.is_null() {
            let next = read::<*mut u8>(block, BDESC_LINK);
            let flags = AtomicU16::from_ptr(block.add(BDESC_FLAGS).cast());
            flags.fetch_or(BF_NONMOVING_SWEEPING_VALUE as u16, Ordering::Relaxed);
            flags.fetch_and(!(BF_MARKED_VALUE as u16), Ordering::Relaxed);
            prepend(block, &raw mut nonmoving_compact_objects);
            block = next;
        }
        n_nonmoving_compact_blocks = n_nonmoving_compact_blocks
            .wrapping_add(read::<usize>(oldest_gen, GEN_N_COMPACT_BLOCKS));
        nonmoving_compact_words = n_nonmoving_compact_blocks.wrapping_mul(BLOCK_WORDS);
        write(oldest_gen, GEN_COMPACT_OBJECTS, ptr::null_mut::<u8>());
        write(oldest_gen, GEN_N_COMPACT_BLOCKS, 0usize);
        nonmoving_segment_live_words = 0;
    }
}

/// Free dead compact regions and publish the marked list.
///
/// # Safety
///
/// The marker has finished and the caller owns the compact-object lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingSweepCompactObjects() {
    unsafe {
        let mut block = nonmoving_compact_objects;
        while !block.is_null() {
            let next = read::<*mut u8>(block, BDESC_LINK);
            let start = read::<*mut u8>(block, BDESC_START);
            compactFree(read(start, COMPACT_BLOCK_OWNER));
            block = next;
        }
        nonmoving_compact_objects = nonmoving_marked_compact_objects;
        n_nonmoving_compact_blocks = n_nonmoving_marked_compact_blocks;
        nonmoving_marked_compact_objects = ptr::null_mut();
        n_nonmoving_marked_compact_blocks = 0;
    }
}

// Note [Sequential nonmoving collection phases]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Mutators remain stopped during this first native nonmoving collector. The
// mark fixpoint provider owns weak pointers and thread resurrection. Sweep
// mutable lists before freeing objects that they may reference.

/// Finish a nonmoving major collection before mutators resume.
///
/// # Safety
///
/// The collector owns `gct`, all capabilities, and the stable-pointer lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_finish_nonmoving(
    _config: GcConfig,
    _cap: *mut u8,
    _gct: *mut u8,
    dead: *mut *mut u8,
    resurrected: *mut *mut u8,
    live_words: *mut usize,
    live_blocks: *mut usize,
) {
    unsafe {
        let promoted_words = read::<usize>(oldest_gen, GEN_N_LARGE_WORDS)
            .wrapping_add(read::<usize>(oldest_gen, GEN_N_COMPACT_BLOCKS) * BLOCK_WORDS);
        let promoted_blocks =
            read::<usize>(oldest_gen, GEN_N_LARGE_BLOCKS)
                .wrapping_add(read::<usize>(oldest_gen, GEN_N_COMPACT_BLOCKS));
        ghc_rust_gc_resize_generations();
        ghc_rust_nonmoving_prepare_mark();

        let queue = stgMallocBytes(MARK_QUEUE_SIZE, c"nonmoving mark queue".as_ptr()).cast::<u8>();
        if queue.is_null() {
            barf(c"native nonmoving finish: mark queue allocation failed".as_ptr());
        }
        ptr::write_bytes(queue, 0, MARK_QUEUE_SIZE);
        initMarkQueue(queue);
        current_mark_queue = queue;
        markCAFs(mark_root, queue.cast());
        for index in 0..n_capabilities as usize {
            let cap = AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed);
            markCapability(mark_root, queue.cast(), cap, true);
        }
        markStablePtrTable(mark_root, queue.cast());
        ghc_rust_nonmoving_prepare_lists(queue, resurrected.read());
        ghc_rust_nonmoving_mark_fixpoint(queue, dead, resurrected);
        ghc_rust_nonmoving_sweep_mut_lists();
        current_mark_queue = ptr::null_mut();
        freeMarkQueue(queue);
        stgFree(queue.cast());

        nonmoving_large_words = count_words(nonmoving_marked_large_objects);
        nonmoving_compact_words = n_nonmoving_marked_compact_blocks.wrapping_mul(BLOCK_WORDS);
        let retained_words = nonmoving_segment_live_words
            .wrapping_add(nonmoving_large_words)
            .wrapping_add(nonmoving_compact_words);
        write(oldest_gen, GEN_LIVE_ESTIMATE, retained_words);
        ghc_rust_gc_resize_generations();
        nonmovingSweepLargeObjects();
        nonmovingSweepCompactObjects();
        ghc_rust_nonmoving_sweep_stable_names();
        let heap = ptr::addr_of_mut!(nonmovingHeap);
        ghc_rust_sweep_segments(
            heap.add(HEAP_SWEEP_LIST).cast(),
            read::<*const u8>(heap, HEAP_ALLOCATORS),
            AtomicU8::from_ptr(&raw mut nonmovingMarkEpoch).load(Ordering::Acquire),
        );
        *live_words = live_words
            .read()
            .wrapping_sub(promoted_words)
            .wrapping_add(retained_words);
        *live_blocks = live_blocks
            .read()
            .wrapping_sub(promoted_blocks)
            .wrapping_add(n_nonmoving_large_blocks.wrapping_add(n_nonmoving_compact_blocks));
    }
}
