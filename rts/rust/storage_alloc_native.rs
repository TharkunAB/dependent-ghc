#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("STORAGE_NATIVE_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8 && BLOCK_BYTES == 4096 && BDESCR_BYTES == 64);
const _: () = assert!(MUTEX_BYTES == 40 && MUTEX_ALIGN == 8);

#[repr(C, align(8))]
pub struct NativeMutex([u8; MUTEX_BYTES]);

#[unsafe(no_mangle)]
pub static mut sm_mutex: NativeMutex = NativeMutex([0; MUTEX_BYTES]);
#[unsafe(no_mangle)]
pub static mut generations: *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut g0: *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut oldest_gen: *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut large_alloc_lim: usize = 0;
#[unsafe(no_mangle)]
pub static mut nurseries: *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut n_nurseries: u32 = 0;
#[unsafe(no_mangle)]
pub static mut next_nursery: [usize; MAX_NUMA_NODES_VALUE] = [0; MAX_NUMA_NODES_VALUE];
#[unsafe(no_mangle)]
pub static mut exec_block: *mut u8 = null_mut();

unsafe extern "C" {
    static mut RtsFlags: u8;
    static mut capabilities: *mut *mut u8;
    static n_capabilities: u32;
    static n_numa_nodes: u32;
    static mut N: u32;
    #[cfg(ghc_rts_threaded)]
    static mut gc_alloc_block_sync: usize;
    static mut dyn_caf_list: *mut u8;
    static mut debug_caf_list: *mut u8;
    static mut revertible_caf_list: *mut u8;
    static stg_END_TSO_QUEUE_closure: u8;
    fn allocGroupOnNode(node: u32, blocks: usize) -> *mut u8;
    fn allocBlockOnNode(node: u32) -> *mut u8;
    fn allocBlockOnNode_lock(node: u32) -> *mut u8;
    fn allocLargeChunkOnNode(node: u32, min: usize, max: usize) -> *mut u8;
    fn initMBlocks();
    fn initBlockAllocator();
    fn initGcThreads(from: u32, to: u32);
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    fn nonmovingInit();
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    fn nonmovingInitCapability(cap: *mut u8);
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgReallocBytes(pointer: *mut c_void, bytes: usize, label: *const c_char) -> *mut c_void;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_init(mutex: *mut c_void, attributes: *const c_void) -> c_int;
    fn exitHeapOverflow() -> !;
    fn barf(format: *const c_char, ...) -> !;
}

struct SmLock;

impl SmLock {
    fn acquire() -> Self {
        #[cfg(ghc_rts_threaded)]
        unsafe {
            if pthread_mutex_lock((&raw mut sm_mutex).cast()) != 0 {
                barf(c"storage allocator mutex lock failed".as_ptr());
            }
        }
        Self
    }
}

impl Drop for SmLock {
    fn drop(&mut self) {
        #[cfg(ghc_rts_threaded)]
        unsafe {
            if pthread_mutex_unlock((&raw mut sm_mutex).cast()) != 0 {
                barf(c"storage allocator mutex unlock failed".as_ptr());
            }
        }
    }
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) };
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { read((&raw const RtsFlags).cast(), offset) }
}

#[inline]
unsafe fn init_bdescr(descriptor: *mut u8, generation: *mut u8) {
    unsafe {
        write(descriptor, BD_GEN, generation);
        let no = read::<u32>(generation, GEN_NO) as u16;
        write(descriptor, BD_GEN_NO, no);
        write(descriptor, BD_DEST_NO, no);
    }
}

#[inline]
unsafe fn link_onto(descriptor: *mut u8, list: *mut *mut u8) {
    unsafe {
        let old = list.read();
        write(descriptor, BD_LINK, old);
        write(descriptor, BD_BACK, null_mut::<u8>());
        if !old.is_null() {
            write(old, BD_BACK, descriptor);
        }
        list.write(descriptor);
    }
}

#[inline]
unsafe fn account_nursery_block(cap: *mut u8, descriptor: *mut u8) {
    unsafe {
        let start = read::<*mut u8>(descriptor, BD_START);
        let free = read::<*mut u8>(descriptor, BD_FREE);
        let used = (free.addr() - start.addr()) / WORD_BYTES;
        let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
        write(cap, CAP_TOTAL_ALLOCATED, total.wrapping_add(used as u64));
    }
}

/// Reset one generation to its initial GC state.
///
/// # Safety
///
/// `generation` must point to `GENERATION_BYTES` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initGeneration(generation: *mut u8, number: c_int) {
    unsafe {
        write_bytes(generation, 0, GENERATION_BYTES);
        write(generation, GEN_NO, number as u32);
        let end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        write(generation, GEN_THREADS, end);
        write(generation, GEN_OLD_THREADS, end);
        #[cfg(ghc_rts_threaded)]
        write(generation, GEN_SYNC_LOCK, 1usize);
    }
}

#[inline]
unsafe fn capability(index: u32) -> *mut u8 {
    unsafe { capabilities.add(index as usize).read() }
}

#[inline]
unsafe fn nursery(index: u32) -> *mut u8 {
    unsafe { nurseries.add(index as usize * NURSERY_BYTES) }
}

unsafe fn alloc_nursery(mut blocks: usize, mut tail: *mut u8) -> *mut u8 {
    let mut first = tail;
    while blocks != 0 {
        let wanted = blocks.min(BLOCKS_PER_MBLOCK_VALUE);
        let group = unsafe { allocLargeChunkOnNode(0, 1, wanted) };
        let count = unsafe { read::<u32>(group, BD_BLOCKS) as usize };
        if count == 0 || count > blocks {
            unsafe { barf(c"alloc_nursery: invalid block group".as_ptr()) };
        }
        for index in 0..count {
            let descriptor = group.wrapping_add(index * BDESCR_BYTES);
            let previous = if index == 0 {
                null_mut()
            } else {
                descriptor.wrapping_sub(BDESCR_BYTES)
            };
            let next = if index + 1 == count {
                tail
            } else {
                descriptor.wrapping_add(BDESCR_BYTES)
            };
            unsafe {
                init_bdescr(descriptor, g0);
                write(descriptor, BD_BLOCKS, 1u32);
                write(descriptor, BD_FLAGS, 0u16);
                write(descriptor, BD_BACK, previous);
                write(descriptor, BD_LINK, next);
                let start = read::<*mut u8>(descriptor, BD_START);
                write(descriptor, BD_FREE, start);
            }
        }
        if !tail.is_null() {
            unsafe {
                write(
                    tail,
                    BD_BACK,
                    group.wrapping_add((count - 1) * BDESCR_BYTES),
                )
            };
        }
        first = group;
        tail = group;
        blocks -= count;
    }
    first
}

/// Allocate a nursery chain on the current native node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_alloc_nursery(blocks: usize, tail: *mut u8) -> *mut u8 {
    unsafe { alloc_nursery(blocks, tail) }
}

unsafe fn assign_nursery(cap: *mut u8, index: u32) {
    unsafe {
        let owned = nursery(index);
        let first = read::<*mut u8>(owned, NURSERY_BLOCKS);
        write(cap, CAP_REG_NURSERY, owned);
        write(cap, CAP_REG_CURRENT_NURSERY, first);
        write(cap, CAP_REG_CURRENT_ALLOC, null_mut::<u8>());
        let start = read::<*mut u8>(first, BD_START);
        write(first, BD_FREE, start);
    }
}

/// Add capabilities and their block-backed nurseries to native storage.
///
/// # Safety
///
/// Capabilities from `from` to `to` must already be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn storageAddCapabilities(from: u32, to: u32) {
    unsafe {
        if n_numa_nodes != 1 || to < from {
            barf(c"storageAddCapabilities: unsupported capability layout".as_ptr());
        }
        let min_alloc = flag::<u32>(FLAGS_MIN_ALLOC) as usize;
        let chunk = flag::<i32>(FLAGS_NURSERY_CHUNK);
        if min_alloc == 0 || chunk < 0 {
            barf(c"storageAddCapabilities: invalid nursery size".as_ptr());
        }
        let new_count = if chunk == 0 {
            to as usize
        } else {
            let total = (to as usize).saturating_mul(min_alloc);
            (total / chunk as usize).max(to as usize)
        };
        if new_count > u32::MAX as usize {
            barf(c"storageAddCapabilities: nursery count overflow".as_ptr());
        }
        let Some(bytes) = new_count.checked_mul(NURSERY_BYTES) else {
            barf(c"storageAddCapabilities: nursery size overflow".as_ptr());
        };
        let old = nurseries;
        nurseries = if from == 0 {
            stgMallocBytes(bytes, c"storage nurseries".as_ptr()).cast()
        } else {
            stgReallocBytes(old.cast(), bytes, c"storage nurseries".as_ptr()).cast()
        };
        for index in 0..from {
            let cap = capability(index);
            let old_owned = read::<*mut u8>(cap, CAP_REG_NURSERY);
            let number = (old_owned.addr() - old.addr()) / NURSERY_BYTES;
            write(cap, CAP_REG_NURSERY, nursery(number as u32));
        }
        let per_nursery = if chunk == 0 {
            min_alloc
        } else {
            chunk as usize
        };
        for index in n_nurseries..new_count as u32 {
            let owned = nursery(index);
            let first = alloc_nursery(per_nursery, null_mut());
            write(owned, NURSERY_BLOCKS, first);
            write(owned, NURSERY_N_BLOCKS, per_nursery);
        }
        n_nurseries = new_count as u32;
        for index in from..to {
            let cap = capability(index);
            let next = AtomicUsize::from_ptr((&raw mut next_nursery).cast::<usize>())
                .fetch_add(1, Ordering::Relaxed);
            assign_nursery(cap, next as u32);
            let mut_list = read::<*mut *mut u8>(cap, CAP_MUT_LISTS);
            for generation in 1..flag::<u32>(FLAGS_GENERATIONS) {
                mut_list.add(generation as usize).write(allocBlockOnNode(0));
            }
        }
        #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
        if flag::<bool>(FLAGS_USE_NONMOVING) {
            for index in from..to {
                nonmovingInitCapability(capability(index));
            }
        }
        initGcThreads(from, to);
    }
}

/// Initialize native generation and nursery ownership.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initStorage() {
    unsafe {
        if !generations.is_null() {
            return;
        }
        #[cfg(not(all(ghc_rts_threaded, not(ghc_rts_profiling))))]
        if flag::<bool>(FLAGS_USE_NONMOVING) {
            barf(c"native storage: this RTS way does not support non-moving GC".as_ptr());
        }
        if n_numa_nodes != 1 {
            barf(c"native storage: NUMA is not implemented".as_ptr());
        }
        initMBlocks();
        initBlockAllocator();
        #[cfg(ghc_rts_threaded)]
        if pthread_mutex_init((&raw mut sm_mutex).cast(), core::ptr::null()) != 0 {
            barf(c"native storage mutex initialization failed".as_ptr());
        }
        #[cfg(ghc_rts_threaded)]
        (&raw mut gc_alloc_block_sync).write(1);

        let count = flag::<u32>(FLAGS_GENERATIONS) as usize;
        if count == 0 || count > 64 {
            barf(c"native storage: invalid generation count".as_ptr());
        }
        generations =
            stgMallocBytes(count * GENERATION_BYTES, c"storage generations".as_ptr()).cast();
        for index in 0..count {
            initGeneration(generations.add(index * GENERATION_BYTES), index as c_int);
        }
        g0 = generations;
        oldest_gen = generations.add((count - 1) * GENERATION_BYTES);
        for index in 0..count {
            let generation = generations.add(index * GENERATION_BYTES);
            let destination = if index + 1 == count {
                generation
            } else {
                generation.add(GENERATION_BYTES)
            };
            write(generation, GEN_TO, destination);
        }
        #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
        nonmovingInit();
        let compact = flag::<bool>(FLAGS_COMPACT);
        let sweep = flag::<bool>(FLAGS_SWEEP);
        if compact || sweep {
            if count == 1 {
                barf(c"native storage: compact or sweep requires multiple generations".as_ptr());
            }
            write(oldest_gen, GEN_MARK, 1i32);
            if compact {
                write(oldest_gen, GEN_COMPACT, 1i32);
            }
        }
        let limit = flag::<u32>(FLAGS_LARGE_ALLOC);
        let blocks = if limit == 0 {
            flag::<u32>(FLAGS_MIN_ALLOC)
        } else {
            limit
        };
        large_alloc_lim = blocks as usize * BLOCK_WORDS;
        dyn_caf_list = 3usize as *mut u8;
        debug_caf_list = 3usize as *mut u8;
        revertible_caf_list = 3usize as *mut u8;
        exec_block = null_mut();
        N = 0;
        (&raw mut next_nursery).write([0; MAX_NUMA_NODES_VALUE]);
        storageAddCapabilities(0, n_capabilities);
    }
}

/// Move to an unused nursery chunk when one is available.
///
/// # Safety
///
/// `cap` must be a live capability with an initialized nursery.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getNewNursery(cap: *mut u8) -> bool {
    unsafe {
        let cursor = AtomicUsize::from_ptr((&raw mut next_nursery).cast::<usize>());
        loop {
            let index = cursor.load(Ordering::Relaxed);
            if index >= n_nurseries as usize {
                return false;
            }
            if cursor
                .compare_exchange_weak(index, index + 1, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                assign_nursery(cap, index as u32);
                return true;
            }
        }
    }
}

/// Reset all capability nursery cursors after collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resetNurseries() {
    unsafe {
        AtomicUsize::from_ptr((&raw mut next_nursery).cast::<usize>()).store(0, Ordering::Relaxed);
        for index in 0..n_capabilities {
            let next = AtomicUsize::from_ptr((&raw mut next_nursery).cast::<usize>())
                .fetch_add(1, Ordering::Relaxed);
            assign_nursery(capability(index), next as u32);
        }
    }
}

/// Count all nursery blocks owned by native storage.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn countNurseryBlocks() -> usize {
    let mut total = 0;
    unsafe {
        for index in 0..n_nurseries {
            total += read::<usize>(nursery(index), NURSERY_N_BLOCKS);
        }
    }
    total
}

/// Charge one allocation to its owning thread and cost centre.
///
/// # Safety
///
/// `cap` must be the current capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn accountAllocation(cap: *mut u8, words: usize) {
    unsafe {
        let tso = read::<*mut u8>(cap, CAP_REG_CURRENT_TSO);
        if !tso.is_null() {
            let limit = read::<i64>(tso, TSO_ALLOC_LIMIT);
            write(
                tso,
                TSO_ALLOC_LIMIT,
                limit.wrapping_sub(words.wrapping_mul(WORD_BYTES) as i64),
            );
        }
        #[cfg(ghc_rts_profiling)]
        {
            let ccs = read::<*mut u8>(cap, CAP_REG_CCCS);
            let total = read::<u64>(ccs, CCS_MEM_ALLOC);
            write(
                ccs,
                CCS_MEM_ALLOC,
                total.wrapping_add(words.wrapping_sub(PROF_HEADER_WORDS) as u64),
            );
        }
    }
}

/// Append one closure to a capability's mutable list for `generation`.
///
/// # Safety
///
/// `cap` must own the mutable list for `generation`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recordMutableCap(closure: *const u8, cap: *mut u8, generation: u32) {
    unsafe {
        let lists = read::<*mut *mut u8>(cap, CAP_MUT_LISTS);
        let slot = lists.add(generation as usize);
        let mut descriptor = slot.read();
        let start = read::<*mut u8>(descriptor, BD_START);
        let free =
            AtomicUsize::from_ptr(descriptor.add(BD_FREE).cast::<usize>()).load(Ordering::Relaxed);
        if free >= start.addr() + BLOCK_BYTES {
            let next = allocBlockOnNode_lock(read::<u32>(cap, CAP_NODE));
            write(next, BD_LINK, descriptor);
            let next_start = read::<*mut u8>(next, BD_START);
            write(next, BD_FREE, next_start);
            descriptor = next;
            slot.write(next);
        }
        let free = read::<*mut u8>(descriptor, BD_FREE);
        AtomicUsize::from_ptr(free.cast()).store(closure.addr(), Ordering::Relaxed);
        write(descriptor, BD_FREE, free.add(WORD_BYTES));
    }
}

/// Record a mutation when its closure belongs to an older generation.
///
/// # Safety
///
/// `closure` must point into a live heap block and `cap` must own its list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn recordClosureMutated(cap: *mut u8, closure: *mut u8) {
    unsafe {
        let descriptor = descriptor_for(closure);
        let generation = read::<u16>(descriptor, BD_GEN_NO);
        if generation != 0 {
            recordMutableCap(closure, cap, generation as u32);
        }
    }
}

// Note [Native storage allocation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Small RTS allocations use a block outside the active STG nursery block.
// This keeps Hp and the C allocation API from writing into the same block.
// Large allocations belong to generation zero and use a whole block group.
// Each capability owns its small and pinned allocation blocks.

/// Allocate from a capability's heap. Return null on a heap limit failure.
///
/// # Safety
///
/// `cap` must own an initialized nursery and generation zero must exist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocateMightFail(cap: *mut u8, words: usize) -> *mut u8 {
    unsafe {
        if words >= LARGE_THRESHOLD_WORDS {
            let Some(bytes) = words.checked_mul(WORD_BYTES) else {
                return null_mut();
            };
            let Some(rounded) = bytes.checked_add(BLOCK_BYTES - 1) else {
                return null_mut();
            };
            let blocks = rounded / BLOCK_BYTES;
            let max_heap = flag::<u32>(FLAGS_MAX_HEAP) as usize;
            if (max_heap != 0 && blocks >= max_heap) || blocks >= i32::MAX as usize {
                return null_mut();
            }
            accountAllocation(cap, words);
            let descriptor;
            {
                let _guard = SmLock::acquire();
                descriptor = allocGroupOnNode(read::<u32>(cap, CAP_NODE), blocks);
                let list = g0.add(GEN_LARGE_OBJECTS).cast::<*mut u8>();
                link_onto(descriptor, list);
                let actual = read::<u32>(descriptor, BD_BLOCKS) as usize;
                let old = read::<usize>(g0, GEN_LARGE_BLOCKS);
                write(g0, GEN_LARGE_BLOCKS, old + actual);
                AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast())
                    .fetch_add(words, Ordering::Relaxed);
            }
            init_bdescr(descriptor, g0);
            write(descriptor, BD_FLAGS, BF_LARGE_VALUE as u16);
            let start = read::<*mut u8>(descriptor, BD_START);
            write(descriptor, BD_FREE, start.add(bytes));
            let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
            write(cap, CAP_TOTAL_ALLOCATED, total.wrapping_add(words as u64));
            return start;
        }

        accountAllocation(cap, words);
        let mut descriptor = read::<*mut u8>(cap, CAP_REG_CURRENT_ALLOC);
        if descriptor.is_null()
            || read::<*mut u8>(descriptor, BD_FREE).addr() + words * WORD_BYTES
                > read::<*mut u8>(descriptor, BD_START).addr() + BLOCK_BYTES
        {
            if !descriptor.is_null() {
                account_nursery_block(cap, descriptor);
            }
            let current = read::<*mut u8>(cap, CAP_REG_CURRENT_NURSERY);
            descriptor = read::<*mut u8>(current, BD_LINK);
            if descriptor.is_null() {
                let _guard = SmLock::acquire();
                descriptor = allocBlockOnNode(read::<u32>(cap, CAP_NODE));
                let nursery = read::<*mut u8>(cap, CAP_REG_NURSERY);
                let count = read::<usize>(nursery, NURSERY_N_BLOCKS);
                write(nursery, NURSERY_N_BLOCKS, count + 1);
                init_bdescr(descriptor, g0);
                write(descriptor, BD_FLAGS, 0u16);
            } else {
                let start = read::<*mut u8>(descriptor, BD_START);
                write(descriptor, BD_FREE, start);
                let next = read::<*mut u8>(descriptor, BD_LINK);
                write(current, BD_LINK, next);
                if !next.is_null() {
                    write(next, BD_BACK, current);
                }
            }
            let nursery = read::<*mut u8>(cap, CAP_REG_NURSERY);
            link_onto(descriptor, nursery.add(NURSERY_BLOCKS).cast());
            write(cap, CAP_REG_CURRENT_ALLOC, descriptor);
        }
        let start = read::<*mut u8>(descriptor, BD_FREE);
        write(descriptor, BD_FREE, start.add(words * WORD_BYTES));
        start
    }
}

/// Allocate from a capability's heap and exit on a heap limit failure.
///
/// # Safety
///
/// `cap` must own an initialized nursery and generation zero must exist.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocate(cap: *mut u8, words: usize) -> *mut u8 {
    let result = unsafe { allocateMightFail(cap, words) };
    if result.is_null() {
        unsafe { exitHeapOverflow() }
    }
    result
}

#[inline]
fn descriptor_for(address: *const u8) -> *mut u8 {
    let offset = address.addr() & (MBLOCK_BYTES - 1);
    let descriptor_offset = (offset / BLOCK_BYTES) * BDESCR_BYTES;
    ((address.addr() & !(MBLOCK_BYTES - 1)) + descriptor_offset) as *mut u8
}

#[inline]
fn aligned_slop_words(address: *const u8, alignment: usize, offset: usize) -> usize {
    (address.addr().wrapping_neg().wrapping_sub(offset) & (alignment - 1)) / WORD_BYTES
}

unsafe fn fresh_pinned_blocks(node: u32) -> *mut u8 {
    let first = unsafe { allocGroupOnNode(node, BLOCKS_PER_MBLOCK_VALUE) };
    for index in 0..BLOCKS_PER_MBLOCK_VALUE {
        let descriptor = first.wrapping_add(index * BDESCR_BYTES);
        let previous = if index == 0 {
            null_mut()
        } else {
            descriptor.wrapping_sub(BDESCR_BYTES)
        };
        let next = if index + 1 == BLOCKS_PER_MBLOCK_VALUE {
            null_mut()
        } else {
            descriptor.wrapping_add(BDESCR_BYTES)
        };
        unsafe {
            init_bdescr(descriptor, g0);
            write(descriptor, BD_BLOCKS, 1u32);
            write(descriptor, BD_BACK, previous);
            write(descriptor, BD_LINK, next);
            let start = read::<*mut u8>(descriptor, BD_START);
            write(descriptor, BD_FREE, start);
        }
    }
    first
}

unsafe fn start_new_pinned_block(cap: *mut u8) -> *mut u8 {
    unsafe {
        let old = read::<*mut u8>(cap, CAP_PINNED_BLOCK);
        if !old.is_null() {
            account_nursery_block(cap, old);
            let list = cap.add(CAP_PINNED_BLOCKS).cast::<*mut u8>();
            link_onto(old, list);
        }

        let mut descriptor = read::<*mut u8>(cap, CAP_PINNED_EMPTY);
        if descriptor.is_null() {
            let _guard = SmLock::acquire();
            descriptor = fresh_pinned_blocks(read::<u32>(cap, CAP_NODE));
        }

        let current = read::<*mut u8>(cap, CAP_REG_CURRENT_NURSERY);
        let next_block = read::<*mut u8>(current, BD_LINK);
        if !next_block.is_null() {
            let start = read::<*mut u8>(next_block, BD_START);
            write(next_block, BD_FREE, start);
            let after = read::<*mut u8>(next_block, BD_LINK);
            write(current, BD_LINK, after);
            if !after.is_null() {
                write(after, BD_BACK, current);
            }
            let nursery = read::<*mut u8>(cap, CAP_REG_NURSERY);
            link_onto(next_block, nursery.add(NURSERY_BLOCKS).cast());
            let current_alloc = read::<*mut u8>(cap, CAP_REG_CURRENT_ALLOC);
            if !current_alloc.is_null() {
                account_nursery_block(cap, current_alloc);
            }
            write(cap, CAP_REG_CURRENT_ALLOC, next_block);
        }

        let next_empty = read::<*mut u8>(descriptor, BD_LINK);
        write(cap, CAP_PINNED_EMPTY, next_empty);
        if !next_empty.is_null() {
            write(next_empty, BD_BACK, null_mut::<u8>());
        }
        let start = read::<*mut u8>(descriptor, BD_START);
        write(descriptor, BD_FREE, start);
        init_bdescr(descriptor, g0);
        write(
            descriptor,
            BD_FLAGS,
            (BF_PINNED_VALUE | BF_LARGE_VALUE | BF_EVACUATED_VALUE) as u16,
        );
        write(cap, CAP_PINNED_BLOCK, descriptor);
        descriptor
    }
}

/// Allocate an aligned pinned object in the native heap.
///
/// # Safety
///
/// `cap` must own an initialized nursery. `alignment` must be a power of two
/// of at least one word. `offset` must be zero or a power of two.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocatePinned(
    cap: *mut u8,
    words: usize,
    alignment: usize,
    offset: usize,
) -> *mut u8 {
    if !alignment.is_power_of_two()
        || alignment < WORD_BYTES
        || (offset != 0 && !offset.is_power_of_two())
    {
        unsafe { barf(c"allocatePinned: invalid alignment".as_ptr()) };
    }
    unsafe {
        let mut descriptor = read::<*mut u8>(cap, CAP_PINNED_BLOCK);
        if descriptor.is_null() {
            descriptor = start_new_pinned_block(cap);
        }
        let alignment_words = alignment / WORD_BYTES;
        let mut free = read::<*mut u8>(descriptor, BD_FREE);
        let mut slop = aligned_slop_words(free, alignment, offset);
        if words
            .checked_add(slop)
            .is_some_and(|size| size < LARGE_THRESHOLD_WORDS)
        {
            let end = read::<*mut u8>(descriptor, BD_START).addr() + BLOCK_BYTES;
            if free.addr() + (words + slop) * WORD_BYTES > end {
                descriptor = start_new_pinned_block(cap);
                free = read::<*mut u8>(descriptor, BD_FREE);
                slop = aligned_slop_words(free, alignment, offset);
            }
            if words
                .checked_add(slop)
                .is_some_and(|size| size < LARGE_THRESHOLD_WORDS)
            {
                write_bytes(free, 0, slop * WORD_BYTES);
                let result = free.add(slop * WORD_BYTES);
                write(descriptor, BD_FREE, result.add(words * WORD_BYTES));
                accountAllocation(cap, words + slop);
                return result;
            }
        }

        let Some(request) = words.checked_add(alignment_words - 1) else {
            return null_mut();
        };
        let result = allocateMightFail(cap, request);
        if result.is_null() {
            return null_mut();
        }
        let large_descriptor = descriptor_for(result);
        let flags = read::<u16>(large_descriptor, BD_FLAGS);
        write(large_descriptor, BD_FLAGS, flags | BF_PINNED_VALUE as u16);
        let slop = aligned_slop_words(result, alignment, offset);
        write_bytes(result, 0, slop * WORD_BYTES);
        let aligned = result.add(slop * WORD_BYTES);
        write_bytes(
            aligned.add(words * WORD_BYTES),
            0,
            (alignment_words - slop - 1) * WORD_BYTES,
        );
        aligned
    }
}
