#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("NONMOVING_STARTUP_LAYOUT_RS"));

const _: () = assert!(size_of::<usize>() == WORD_BYTES && BDESCR_BYTES == 64);
const _: () = assert!(SEGMENT_BYTES % BLOCK_BYTES == 0);

#[unsafe(no_mangle)]
pub static mut nonmoving_alloca_dense_cnt: u8 = 0;

unsafe extern "C" {
    static RtsFlags: u8;
    static mut oldest_gen: *mut u8;
    static mut nonmovingHeap: u8;
    static mut nonmoving_alloca_cnt: u8;
    static mut sm_mutex: u8;
    fn allocGroupOnNode(node: u32, count: usize) -> *mut u8;
    fn freeGroup(descriptor: *mut c_void);
    fn nonmovingInitUpdRemSet(rem_set: *mut u8);
    fn accountAllocation(cap: *mut u8, words: usize);
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn pthread_mutex_lock(mutex: *mut c_void) -> i32;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> i32;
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

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
fn ceil_log2(value: usize) -> usize {
    (usize::BITS - (value - 1).leading_zeros()) as usize
}

unsafe fn init_allocator(allocator: *mut u8, block_size: usize) {
    unsafe {
        let data = (SEGMENT_BYTES - SEGMENT_HEADER_BYTES) / WORD_BYTES * WORD_BYTES;
        let count = data / (block_size + 1);
        if block_size < 8 || block_size > u16::MAX as usize || count == 0 || count >= 0xfff {
            barf(c"native nonmoving startup: invalid allocator size".as_ptr());
        }
        write(allocator, ALLOCATOR_FILLED, ptr::null_mut::<u8>());
        write(allocator, ALLOCATOR_SAVED_FILLED, ptr::null_mut::<u8>());
        write(allocator, ALLOCATOR_ACTIVE, ptr::null_mut::<u8>());
        write(allocator, ALLOCATOR_BLOCK_SIZE, block_size as u16);
        write(allocator, ALLOCATOR_BLOCK_COUNT, count as u16);
        write(
            allocator,
            ALLOCATOR_DIVISION,
            u32::MAX / block_size as u32 + 1,
        );
    }
}

unsafe fn init_allocators() {
    unsafe {
        let heap = (&raw mut nonmovingHeap).cast::<u8>();
        if !read::<*mut u8>(heap, HEAP_ALLOCATORS).is_null() {
            barf(c"native nonmoving startup: allocators already initialized".as_ptr());
        }
        let dense = read::<u16>(&raw const RtsFlags, FLAGS_DENSE_COUNT) as usize;
        if dense == 0 || dense > u8::MAX as usize {
            barf(c"native nonmoving startup: invalid dense allocator count".as_ptr());
        }
        let first_sparse = ceil_log2(8 + (dense - 1) * WORD_BYTES + 1);
        let sparse = ceil_log2(SEGMENT_BYTES)
            .checked_sub(first_sparse)
            .unwrap_or_else(|| {
                barf(c"native nonmoving startup: dense sizes exceed segment".as_ptr())
            });
        let total = dense + sparse;
        if total > u8::MAX as usize {
            barf(c"native nonmoving startup: too many allocators".as_ptr());
        }
        let bytes = total * ALLOCATOR_BYTES;
        let allocators = stgMallocBytes(bytes, c"nonmoving allocators".as_ptr()).cast::<u8>();
        ptr::write_bytes(allocators, 0, bytes);
        for index in 0..total {
            let size = if index < dense {
                8 + index * WORD_BYTES
            } else {
                1usize << (index + first_sparse - dense)
            };
            init_allocator(allocators.add(index * ALLOCATOR_BYTES), size);
        }
        write(heap, HEAP_ALLOCATORS, allocators);
        nonmoving_alloca_dense_cnt = dense as u8;
        nonmoving_alloca_cnt = total as u8;
    }
}

unsafe fn push_free_segment(segment: *mut u8) {
    unsafe {
        let head = (&raw mut nonmovingHeap)
            .cast::<u8>()
            .add(HEAP_FREE)
            .cast::<*mut u8>();
        let free = AtomicPtr::from_ptr(head);
        let mut old = free.load(Ordering::Acquire);
        loop {
            write(segment, SEGMENT_LINK, old);
            match free.compare_exchange_weak(old, segment, Ordering::Release, Ordering::Acquire) {
                Ok(_) => return,
                Err(actual) => old = actual,
            }
        }
    }
}

unsafe fn pop_free_segment() -> *mut u8 {
    unsafe {
        let head = (&raw mut nonmovingHeap)
            .cast::<u8>()
            .add(HEAP_FREE)
            .cast::<*mut u8>();
        let free = AtomicPtr::from_ptr(head);
        let mut segment = free.load(Ordering::Acquire);
        while !segment.is_null() {
            let next = read::<*mut u8>(segment, SEGMENT_LINK);
            match free.compare_exchange_weak(segment, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return segment,
                Err(actual) => segment = actual,
            }
        }
        ptr::null_mut()
    }
}

// Note [Aligned nonmoving segment group]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The first usable block of a megablock is not segment-aligned. Return the
// unaligned prefix to the block allocator. Split the aligned suffix into
// segment-sized groups. Keep each block descriptor's generation and flag.

unsafe fn alloc_aligned_segments(node: u32) -> *mut u8 {
    unsafe {
        let group = allocGroupOnNode(node, BLOCKS_PER_MBLOCK_VALUE);
        if group.is_null() || read::<u32>(group, BDESC_BLOCKS) as usize != BLOCKS_PER_MBLOCK_VALUE {
            barf(c"native nonmoving startup: invalid megablock group".as_ptr());
        }
        let prefix = BLOCKS_PER_MBLOCK_VALUE % SEGMENT_BLOCKS;
        let usable = BLOCKS_PER_MBLOCK_VALUE - prefix;
        if usable == 0 || (usable * BLOCK_BYTES) % SEGMENT_BYTES != 0 {
            barf(c"native nonmoving startup: segment split is invalid".as_ptr());
        }
        let first = group.add(prefix * BDESCR_BYTES);
        let generation = oldest_gen;
        let no = read::<u32>(generation, GEN_NO) as u16;
        for index in 0..usable {
            let descriptor = first.add(index * BDESCR_BYTES);
            let segment_index = index / SEGMENT_BLOCKS;
            let segment_head = first.add(segment_index * SEGMENT_BLOCKS * BDESCR_BYTES);
            write(descriptor, BDESC_GEN, generation);
            write(descriptor, BDESC_GEN_NO, no);
            write(descriptor, BDESC_DEST_NO, no);
            write(descriptor, BDESC_FLAGS, BF_NONMOVING_VALUE as u16);
            if index % SEGMENT_BLOCKS == 0 {
                write(descriptor, BDESC_BLOCKS, SEGMENT_BLOCKS as u32);
                write(
                    descriptor,
                    BDESC_FREE,
                    read::<*mut u8>(descriptor, BDESC_START),
                );
                let next = if index + SEGMENT_BLOCKS < usable {
                    descriptor.add(SEGMENT_BLOCKS * BDESCR_BYTES)
                } else {
                    ptr::null_mut()
                };
                write(descriptor, BDESC_LINK, next);
            } else {
                write(descriptor, BDESC_BLOCKS, 0u32);
                write(descriptor, BDESC_LINK, segment_head);
            }
        }
        if prefix != 0 {
            write(group, BDESC_BLOCKS, prefix as u32);
            freeGroup(group.cast());
        }
        let current_blocks = read::<usize>(generation, GEN_N_BLOCKS);
        let current_words = read::<usize>(generation, GEN_N_WORDS);
        write(generation, GEN_N_BLOCKS, current_blocks + usable);
        write(
            generation,
            GEN_N_WORDS,
            current_words + usable * BLOCK_WORDS,
        );
        first
    }
}

unsafe fn alloc_segment(node: u32) -> *mut u8 {
    unsafe {
        let segment = pop_free_segment();
        if !segment.is_null() {
            return segment;
        }
        let mut descriptor = alloc_aligned_segments(node);
        while !read::<*mut u8>(descriptor, BDESC_LINK).is_null() {
            let next = read::<*mut u8>(descriptor, BDESC_LINK);
            let spare = read::<*mut u8>(descriptor, BDESC_START);
            push_free_segment(spare);
            descriptor = next;
        }
        let segment = read::<*mut u8>(descriptor, BDESC_START);
        if segment.addr() % SEGMENT_BYTES != 0 {
            barf(c"native nonmoving startup: unaligned segment".as_ptr());
        }
        segment
    }
}

unsafe fn init_segment(segment: *mut u8, index: usize, block_count: usize) {
    unsafe {
        let descriptor = descriptor_for(segment);
        write(segment, SEGMENT_LINK, ptr::null_mut::<u8>());
        write(segment, SEGMENT_TODO_LINK, ptr::null_mut::<u8>());
        write(segment, SEGMENT_NEXT_FREE, 0u16);
        #[cfg(ghc_rts_debug)]
        write(segment, SEGMENT_STATE, SEGMENT_STATE_CURRENT as u32);
        write(descriptor, BDESC_ALLOCATOR_IDX, index as u16);
        write(descriptor, BDESC_NEXT_FREE_SNAP, 0u16);
        let bitmap_end = segment.addr() + SEGMENT_HEADER_BYTES + block_count;
        let data = bitmap_end.div_ceil(WORD_BYTES) * WORD_BYTES;
        write(
            descriptor,
            BDESC_SCAN,
            ptr::with_exposed_provenance_mut::<u8>(data),
        );
        ptr::write_bytes(segment.add(SEGMENT_BITMAP), 0, block_count);
    }
}

unsafe fn push_filled_segment(allocator: *mut u8, segment: *mut u8) {
    unsafe {
        #[cfg(ghc_rts_debug)]
        write(segment, SEGMENT_STATE, SEGMENT_STATE_FILLED as u32);
        let filled = AtomicPtr::from_ptr(allocator.add(ALLOCATOR_FILLED).cast::<*mut u8>());
        let mut old = filled.load(Ordering::Acquire);
        loop {
            write(segment, SEGMENT_LINK, old);
            match filled.compare_exchange_weak(old, segment, Ordering::Release, Ordering::Acquire) {
                Ok(_) => return,
                Err(actual) => old = actual,
            }
        }
    }
}

unsafe fn pop_active_segment(allocator: *mut u8) -> *mut u8 {
    unsafe {
        let active = AtomicPtr::from_ptr(allocator.add(ALLOCATOR_ACTIVE).cast::<*mut u8>());
        let mut segment = active.load(Ordering::Acquire);
        while !segment.is_null() {
            let next = read::<*mut u8>(segment, SEGMENT_LINK);
            match active.compare_exchange_weak(segment, next, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return segment,
                Err(actual) => segment = actual,
            }
        }
        ptr::null_mut()
    }
}

unsafe fn alloc_segment_locked(node: u32) -> *mut u8 {
    unsafe {
        let mutex = (&raw mut sm_mutex).cast::<c_void>();
        if pthread_mutex_lock(mutex) != 0 {
            barf(c"native nonmoving allocation: storage lock failed".as_ptr());
        }
        let segment = alloc_segment(node);
        if pthread_mutex_unlock(mutex) != 0 {
            barf(c"native nonmoving allocation: storage unlock failed".as_ptr());
        }
        segment
    }
}

/// Initialize allocator metadata for the sequential nonmoving collector.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingInit() {
    unsafe {
        if !read::<bool>(&raw const RtsFlags, FLAGS_NONMOVING) {
            return;
        }
        init_allocators();
    }
}

/// Stop the sequential nonmoving collector.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingExit() {
    // The sequential collector has no background worker to stop.
}

/// Allocate current segments and a remembered set for a new capability.
///
/// # Safety
///
/// The caller holds the storage manager lock, or no mutator threads are running.
/// The capability is initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingInitCapability(cap: *mut u8) {
    unsafe {
        let heap = (&raw const nonmovingHeap).cast::<u8>();
        let allocators = read::<*mut u8>(heap, HEAP_ALLOCATORS);
        let count = nonmoving_alloca_cnt as usize;
        if allocators.is_null()
            || count == 0
            || !read::<*mut u8>(cap, CAP_CURRENT_SEGMENTS).is_null()
        {
            barf(c"native nonmoving startup: capability state is invalid".as_ptr());
        }
        let segments = stgMallocBytes(
            count * size_of::<*mut u8>(),
            c"nonmoving current segments".as_ptr(),
        )
        .cast::<*mut u8>();
        for index in 0..count {
            let allocator = allocators.add(index * ALLOCATOR_BYTES);
            let segment = alloc_segment(read::<u32>(cap, CAP_NODE));
            let block_count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT) as usize;
            init_segment(segment, index, block_count);
            segments.add(index).write(segment);
        }
        write(cap, CAP_CURRENT_SEGMENTS, segments);
        let rem_set = cap.add(CAP_UPD_REM_SET);
        nonmovingInitUpdRemSet(rem_set);
    }
}

/// Allocate one closure in the nonmoving heap for a mutator.
///
/// # Safety
///
/// The caller owns `cap` and will initialize the returned closure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingAllocate(cap: *mut u8, words: usize) -> *mut u8 {
    unsafe {
        let bytes = words
            .checked_mul(WORD_BYTES)
            .unwrap_or_else(|| barf(c"native nonmoving allocation: size overflow".as_ptr()));
        if bytes == 0 || bytes >= SEGMENT_BYTES {
            barf(c"native nonmoving allocation: invalid closure size".as_ptr());
        }
        let heap = (&raw const nonmovingHeap).cast::<u8>();
        let allocators = read::<*mut u8>(heap, HEAP_ALLOCATORS);
        let count = nonmoving_alloca_cnt as usize;
        let segments = read::<*mut *mut u8>(cap, CAP_CURRENT_SEGMENTS);
        if allocators.is_null() || segments.is_null() || count == 0 {
            barf(c"native nonmoving allocation: allocator is not initialized".as_ptr());
        }
        let mut index = 0;
        while index < count {
            let allocator = allocators.add(index * ALLOCATOR_BYTES);
            if read::<u16>(allocator, ALLOCATOR_BLOCK_SIZE) as usize >= bytes {
                break;
            }
            index += 1;
        }
        if index == count {
            barf(c"native nonmoving allocation: no size class".as_ptr());
        }
        let allocator = allocators.add(index * ALLOCATOR_BYTES);
        let block_size = read::<u16>(allocator, ALLOCATOR_BLOCK_SIZE) as usize;
        let block_count = read::<u16>(allocator, ALLOCATOR_BLOCK_COUNT) as usize;
        let segment = segments.add(index).read();
        if segment.is_null() || block_count == 0 {
            barf(c"native nonmoving allocation: current segment is invalid".as_ptr());
        }
        accountAllocation(cap, words);
        let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
        write(cap, CAP_TOTAL_ALLOCATED, total.wrapping_add(words as u64));

        let slot = read::<u16>(segment, SEGMENT_NEXT_FREE) as usize;
        if slot >= block_count || read::<u8>(segment, SEGMENT_BITMAP + slot) != 0 {
            barf(c"native nonmoving allocation: current slot is invalid".as_ptr());
        }
        let data = (SEGMENT_HEADER_BYTES + block_count).div_ceil(WORD_BYTES) * WORD_BYTES;
        let closure = segment.add(data + slot * block_size);
        let mut next = slot + 1;
        while next < block_count && read::<u8>(segment, SEGMENT_BITMAP + next) != 0 {
            next += 1;
        }
        if next < block_count {
            write(segment, SEGMENT_NEXT_FREE, next as u16);
        } else {
            write(segment, SEGMENT_NEXT_FREE, block_count as u16);
            let descriptor = descriptor_for(segment);
            let snapshot = read::<u16>(descriptor, BDESC_NEXT_FREE_SNAP) as usize;
            if snapshot > block_count {
                barf(c"native nonmoving allocation: invalid segment snapshot".as_ptr());
            }
            let estimate = AtomicUsize::from_ptr(oldest_gen.add(GEN_LIVE_ESTIMATE).cast());
            estimate.fetch_add(
                (block_count - snapshot) * block_size / WORD_BYTES,
                Ordering::Relaxed,
            );
            push_filled_segment(allocator, segment);
            let mut replacement = pop_active_segment(allocator);
            if replacement.is_null() {
                replacement = alloc_segment_locked(read::<u32>(cap, CAP_NODE));
                init_segment(replacement, index, block_count);
            }
            write(replacement, SEGMENT_LINK, ptr::null_mut::<u8>());
            #[cfg(ghc_rts_debug)]
            write(replacement, SEGMENT_STATE, SEGMENT_STATE_CURRENT as u32);
            segments.add(index).write(replacement);
        }
        closure
    }
}
