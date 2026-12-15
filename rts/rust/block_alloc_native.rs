#![no_std]

use core::ffi::{c_char, c_void};
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("BLOCK_ALLOC_LAYOUT_RS"));

const _: () = assert!(BDESCR_BYTES == 64 && BLOCK_BYTES == 4096);
const _: () = assert!(FIRST_BLOCK_BYTES % BLOCK_BYTES == 0);

#[unsafe(no_mangle)]
pub static mut n_alloc_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut hw_alloc_blocks: usize = 0;
#[unsafe(no_mangle)]
pub static mut n_alloc_blocks_by_node: [usize; MAX_NUMA_NODES_VALUE] = [0; MAX_NUMA_NODES_VALUE];

static LOCK: AtomicBool = AtomicBool::new(false);
static mut FREE_GROUPS: *mut u8 = null_mut();
static mut DEFER_MBLOCK_FREES: bool = false;
static mut DEFERRED_GROUPS: *mut u8 = null_mut();

unsafe extern "C" {
    fn getMBlocks(count: u32) -> *mut c_void;
    fn freeMBlocks(address: *mut c_void, count: u32);
    fn barf(format: *const c_char, ...) -> !;
}

struct BlockLock;

impl BlockLock {
    fn acquire() -> Self {
        while LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for BlockLock {
    fn drop(&mut self) {
        LOCK.store(false, Ordering::Release);
    }
}

#[inline]
unsafe fn read<T: Copy>(descriptor: *const u8, offset: usize) -> T {
    unsafe { descriptor.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(descriptor: *mut u8, offset: usize, value: T) {
    unsafe { descriptor.add(offset).cast::<T>().write(value) };
}

#[inline]
fn next_descriptor(descriptor: *mut u8, blocks: usize) -> *mut u8 {
    descriptor.wrapping_add(blocks * BDESCR_BYTES)
}

#[inline]
fn mblock_base(descriptor: *const u8) -> usize {
    descriptor.addr() & !(MBLOCK_BYTES - 1)
}

#[inline]
fn first_descriptor(mblock: *mut u8) -> *mut u8 {
    mblock.wrapping_add((FIRST_BLOCK_BYTES / BLOCK_BYTES) * BDESCR_BYTES)
}

#[inline]
fn descriptor_for(address: *const u8) -> *mut u8 {
    let offset = address.addr() & (MBLOCK_BYTES - 1);
    let block_offset = (offset / BLOCK_BYTES) * BDESCR_BYTES;
    ((address.addr() & !(MBLOCK_BYTES - 1)) + block_offset) as *mut u8
}

#[inline]
unsafe fn blocks(descriptor: *const u8) -> usize {
    unsafe { read::<u32>(descriptor, BD_BLOCKS) as usize }
}

#[inline]
unsafe fn free_next(descriptor: *const u8) -> *mut u8 {
    unsafe { read::<*mut u8>(descriptor, BD_LINK) }
}

// Note [Native block groups]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~
// A megablock stores its descriptors before FIRST_BLOCK_BYTES. Each block
// descriptor maps to one 4096-byte data block through the C Bdescr formula.
// The first descriptor of a group owns its size. Other descriptors point to
// that head. Free groups use their head link and back pointers for one
// first-fit list. The allocator checks adjacent descriptors before it returns
// a complete megablock.

unsafe fn init_descriptors(mblock: *mut u8, node: u16) -> *mut u8 {
    let first = first_descriptor(mblock);
    for i in 0..BLOCKS_PER_MBLOCK_VALUE {
        let descriptor = next_descriptor(first, i);
        unsafe {
            write_bytes(descriptor, 0, BDESCR_BYTES);
            write(
                descriptor,
                BD_START,
                mblock.wrapping_add(FIRST_BLOCK_BYTES + i * BLOCK_BYTES),
            );
            write(descriptor, BD_NODE, node);
        }
    }
    first
}

unsafe fn setup_group(head: *mut u8, count: usize, is_free: bool) {
    let limit = count.min(BLOCKS_PER_MBLOCK_VALUE);
    let start = unsafe { read::<*mut u8>(head, BD_START) };
    for i in 0..limit {
        let descriptor = next_descriptor(head, i);
        unsafe {
            write(descriptor, BD_BLOCKS, if i == 0 { count as u32 } else { 0 });
            write(
                descriptor,
                BD_FREE,
                if i == 0 {
                    if is_free {
                        usize::MAX as *mut u8
                    } else {
                        start
                    }
                } else {
                    null_mut()
                },
            );
            write(descriptor, BD_LINK, if i == 0 { null_mut() } else { head });
            write(descriptor, BD_BACK, null_mut::<u8>());
            write(descriptor, BD_GEN, null_mut::<u8>());
            write(descriptor, BD_GEN_NO, 0u16);
            write(descriptor, BD_DEST_NO, 0u16);
            write(descriptor, BD_FLAGS, 0u16);
        }
    }
}

unsafe fn push_free(descriptor: *mut u8) {
    unsafe {
        write(descriptor, BD_LINK, FREE_GROUPS);
        write(descriptor, BD_BACK, null_mut::<u8>());
        if !FREE_GROUPS.is_null() {
            write(FREE_GROUPS, BD_BACK, descriptor);
        }
        FREE_GROUPS = descriptor;
    }
}

unsafe fn unlink_free(descriptor: *mut u8) {
    unsafe {
        let previous: *mut u8 = read(descriptor, BD_BACK);
        let next = free_next(descriptor);
        if previous.is_null() {
            FREE_GROUPS = next;
        } else {
            write(previous, BD_LINK, next);
        }
        if !next.is_null() {
            write(next, BD_BACK, previous);
        }
    }
}

unsafe fn record_alloc(node: usize, count: usize) {
    unsafe {
        n_alloc_blocks += count;
        let by_node = (&raw mut n_alloc_blocks_by_node).cast::<usize>().add(node);
        by_node.write(by_node.read() + count);
        hw_alloc_blocks = hw_alloc_blocks.max(n_alloc_blocks);
    }
}

unsafe fn record_free(node: usize, count: usize) {
    unsafe {
        n_alloc_blocks -= count;
        let by_node = (&raw mut n_alloc_blocks_by_node).cast::<usize>().add(node);
        by_node.write(by_node.read() - count);
    }
}

// Note [Deferred megablock release]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A collection can still inspect a free block descriptor after freeGroup.
// Keep complete megablocks mapped until commitMBlockFreeing ends the cycle.
// Use the group head as the pending-list node. Read its link before release.
unsafe fn release_or_defer_group(head: *mut u8, megablocks: usize) {
    unsafe {
        if DEFER_MBLOCK_FREES {
            write(head, BD_LINK, DEFERRED_GROUPS);
            DEFERRED_GROUPS = head;
        } else {
            freeMBlocks(mblock_base(head) as *mut c_void, megablocks as u32);
        }
    }
}

/// Keep complete megablocks mapped until the current collection ends.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn deferMBlockFreeing() {
    let _guard = BlockLock::acquire();
    unsafe {
        if DEFER_MBLOCK_FREES {
            barf(c"MBlock freeing is already deferred".as_ptr());
        }
        DEFER_MBLOCK_FREES = true;
    }
}

/// Release complete megablocks freed during the current collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn commitMBlockFreeing() {
    let _guard = BlockLock::acquire();
    unsafe {
        if !DEFER_MBLOCK_FREES {
            barf(c"MBlock freeing was never deferred".as_ptr());
        }
        DEFER_MBLOCK_FREES = false;
        let mut group = DEFERRED_GROUPS;
        DEFERRED_GROUPS = null_mut();
        while !group.is_null() {
            let next = free_next(group);
            let count = blocks(group);
            let megablocks =
                1 + count.saturating_sub(BLOCKS_PER_MBLOCK_VALUE) / (MBLOCK_BYTES / BLOCK_BYTES);
            freeMBlocks(mblock_base(group) as *mut c_void, megablocks as u32);
            group = next;
        }
    }
}

/// Reset block group lists and counters before the first allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initBlockAllocator() {
    let _guard = BlockLock::acquire();
    unsafe {
        FREE_GROUPS = null_mut();
        DEFER_MBLOCK_FREES = false;
        DEFERRED_GROUPS = null_mut();
        n_alloc_blocks = 0;
        hw_alloc_blocks = 0;
        (&raw mut n_alloc_blocks_by_node).write([0; MAX_NUMA_NODES_VALUE]);
    }
}

/// Allocate a group of contiguous heap blocks for one capability node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocGroupOnNode(node: u32, count: usize) -> *mut c_void {
    if node as usize >= MAX_NUMA_NODES_VALUE || count == 0 {
        unsafe { barf(c"allocGroupOnNode: invalid request".as_ptr()) };
    }
    let _guard = BlockLock::acquire();
    unsafe {
        if count >= BLOCKS_PER_MBLOCK_VALUE {
            let extra = count - BLOCKS_PER_MBLOCK_VALUE;
            let mega = 1 + extra.div_ceil(MBLOCK_BYTES / BLOCK_BYTES);
            if mega > u32::MAX as usize {
                barf(c"allocGroupOnNode: size overflow".as_ptr());
            }
            let mblock = getMBlocks(mega as u32).cast::<u8>();
            let descriptor = init_descriptors(mblock, node as u16);
            let actual = BLOCKS_PER_MBLOCK_VALUE + (mega - 1) * (MBLOCK_BYTES / BLOCK_BYTES);
            setup_group(descriptor, actual, false);
            record_alloc(node as usize, mega * BLOCKS_PER_MBLOCK_VALUE);
            return descriptor.cast();
        }

        let mut current = FREE_GROUPS;
        while !current.is_null()
            && (blocks(current) < count || read::<u16>(current, BD_NODE) != node as u16)
        {
            current = free_next(current);
        }
        let descriptor = if current.is_null() {
            let mblock = getMBlocks(1).cast::<u8>();
            let head = init_descriptors(mblock, node as u16);
            if count < BLOCKS_PER_MBLOCK_VALUE {
                let remainder = next_descriptor(head, count);
                setup_group(remainder, BLOCKS_PER_MBLOCK_VALUE - count, true);
                push_free(remainder);
            }
            head
        } else {
            unlink_free(current);
            let old = blocks(current);
            if old > count {
                let remainder = next_descriptor(current, count);
                setup_group(remainder, old - count, true);
                push_free(remainder);
            }
            current
        };
        setup_group(descriptor, count, false);
        record_alloc(node as usize, count);
        descriptor.cast()
    }
}

/// Allocate one heap block for one capability node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocBlockOnNode(node: u32) -> *mut c_void {
    unsafe { allocGroupOnNode(node, 1) }
}

/// Allocate a group on the current native node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocGroup(count: usize) -> *mut c_void {
    unsafe { allocGroupOnNode(0, count) }
}

/// Allocate one block on the current native node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocBlock() -> *mut c_void {
    unsafe { allocGroupOnNode(0, 1) }
}

/// Allocate between `min` and `max` contiguous blocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocLargeChunkOnNode(node: u32, min: usize, max: usize) -> *mut c_void {
    if min == 0 || max < min {
        unsafe { barf(c"allocLargeChunkOnNode: invalid range".as_ptr()) };
    }
    unsafe { allocGroupOnNode(node, max) }
}

/// Allocate a large chunk on the current native node.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocLargeChunk(min: usize, max: usize) -> *mut c_void {
    unsafe { allocLargeChunkOnNode(0, min, max) }
}

/// Allocate one group while the allocator serializes the operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocGroup_lock(count: usize) -> *mut c_void {
    unsafe { allocGroup(count) }
}

/// Allocate one block while the allocator serializes the operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocBlock_lock() -> *mut c_void {
    unsafe { allocBlock() }
}

/// Allocate one node's group while the allocator serializes the operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocGroupOnNode_lock(node: u32, count: usize) -> *mut c_void {
    unsafe { allocGroupOnNode(node, count) }
}

/// Allocate one node's block while the allocator serializes the operation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocBlockOnNode_lock(node: u32) -> *mut c_void {
    unsafe { allocBlockOnNode(node) }
}

/// Return a block group to its megablock.
///
/// # Safety
///
/// `descriptor` must be a live group head returned by this allocator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeGroup(descriptor: *mut c_void) {
    let _guard = BlockLock::acquire();
    unsafe { free_group_locked(descriptor.cast()) }
}

unsafe fn free_group_locked(descriptor: *mut u8) {
    let mut head = descriptor.cast::<u8>();
    unsafe {
        let mut count = blocks(head);
        if count == 0 || read::<usize>(head, BD_FREE) == usize::MAX {
            barf(c"freeGroup: invalid block group".as_ptr());
        }
        let node = read::<u16>(head, BD_NODE) as usize;
        if node >= MAX_NUMA_NODES_VALUE {
            barf(c"freeGroup: invalid node".as_ptr());
        }
        if count >= BLOCKS_PER_MBLOCK_VALUE {
            let mega = 1 + (count - BLOCKS_PER_MBLOCK_VALUE) / (MBLOCK_BYTES / BLOCK_BYTES);
            record_free(node, mega * BLOCKS_PER_MBLOCK_VALUE);
            release_or_defer_group(head, mega);
            return;
        }

        record_free(node, count);

        let first = first_descriptor(mblock_base(head) as *mut u8);
        let end = next_descriptor(first, BLOCKS_PER_MBLOCK_VALUE);
        let next = next_descriptor(head, count);
        if next.addr() < end.addr() && read::<usize>(next, BD_FREE) == usize::MAX {
            unlink_free(next);
            count += blocks(next);
        }

        if head != first {
            let tail = head.sub(BDESCR_BYTES);
            let previous = if blocks(tail) == 0 {
                free_next(tail)
            } else {
                tail
            };
            if !previous.is_null() && read::<usize>(previous, BD_FREE) == usize::MAX {
                unlink_free(previous);
                count += blocks(previous);
                head = previous;
            }
        }
        if count == BLOCKS_PER_MBLOCK_VALUE {
            setup_group(head, count, true);
            release_or_defer_group(head, 1);
        } else {
            setup_group(head, count, true);
            push_free(head);
        }
    }
}

/// Release a compact region block through its native block descriptor.
///
/// # Safety
///
/// `block` must point into a live compact region block group.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_free_compact_block(block: *mut u8) {
    unsafe { freeGroup(descriptor_for(block).cast()) }
}

/// Release a complete batch of non-moving segments under one allocator lock.
///
/// # Safety
///
/// `segments` must name `count` live non-moving segment group heads.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_c_free_nonmoving_segment_group(
    segments: *const *mut u8,
    count: usize,
) {
    let _guard = BlockLock::acquire();
    for index in 0..count {
        let segment = unsafe { segments.add(index).read() };
        unsafe { free_group_locked(descriptor_for(segment)) };
    }
}

/// Return a block group while the allocator serializes the operation.
///
/// # Safety
///
/// `descriptor` must be a live group head returned by this allocator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeGroup_lock(descriptor: *mut c_void) {
    unsafe { freeGroup(descriptor) }
}

/// Count the blocks in a linked descriptor list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn countBlocks(mut descriptor: *mut u8) -> usize {
    let mut total = 0usize;
    unsafe {
        while !descriptor.is_null() {
            total = total.wrapping_add(blocks(descriptor));
            descriptor = free_next(descriptor);
        }
    }
    total
}

/// Count allocated blocks without descriptor blocks in later megablocks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn countAllocdBlocks(mut descriptor: *mut u8) -> usize {
    let mut total = 0usize;
    let blocks_per_mblock = MBLOCK_BYTES / BLOCK_BYTES;
    let descriptor_blocks = blocks_per_mblock - BLOCKS_PER_MBLOCK_VALUE;
    unsafe {
        while !descriptor.is_null() {
            let count = blocks(descriptor);
            total = total.wrapping_add(count);
            if count > BLOCKS_PER_MBLOCK_VALUE {
                total = total.wrapping_sub(descriptor_blocks * (count / blocks_per_mblock));
            }
            descriptor = free_next(descriptor);
        }
    }
    total
}

// Note [Eager megablock release]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// freeGroup releases a complete free megablock through freeMBlocks, or queues
// it until the current collection commits. The allocator retains only partial
// free groups after commit. It has no complete megablock for this call.
#[unsafe(no_mangle)]
pub extern "C" fn returnMemoryToOS(_megablocks: u32) -> u32 {
    0
}
