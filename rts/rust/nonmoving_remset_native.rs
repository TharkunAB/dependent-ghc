#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU16, Ordering};

include!(env!("NONMOVING_REMSET_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut upd_rem_set_block_list: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut current_mark_queue: *mut u8 = ptr::null_mut();

static UPD_SET_LOCK: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    static mblock_address_space: u8;
    fn allocGroup(blocks: usize) -> *mut c_void;
    fn freeGroup(descriptor: *mut c_void);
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

struct UpdSetGuard;

impl UpdSetGuard {
    fn acquire() -> Self {
        while UPD_SET_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for UpdSetGuard {
    fn drop(&mut self) {
        UPD_SET_LOCK.store(false, Ordering::Release);
    }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

#[inline]
unsafe fn is_nonmoving_or_static(pointer: *mut u8) -> bool {
    unsafe {
        let range = ptr::addr_of!(mblock_address_space);
        let begin = read::<usize>(range, HEAP_RANGE_BEGIN);
        let end = read::<usize>(range, HEAP_RANGE_END);
        if pointer.addr() < begin || pointer.addr() >= end {
            true
        } else {
            let descriptor = descriptor_for(pointer);
            AtomicU16::from_ptr(descriptor.add(BDESC_FLAGS).cast()).load(Ordering::Acquire) as usize
                & BF_NONMOVING_VALUE
                != 0
        }
    }
}

unsafe fn init_queue(queue: *mut u8, is_upd: bool) {
    unsafe {
        if !read::<*mut u8>(queue, QUEUE_BLOCKS).is_null() {
            barf(c"native remembered set: initializing a nonempty queue".as_ptr());
        }
        let descriptor = allocGroup(MARK_QUEUE_BLOCKS_VALUE).cast::<u8>();
        if descriptor.is_null() {
            barf(c"native remembered set: queue allocation failed".as_ptr());
        }
        let top = read::<*mut u8>(descriptor, BDESC_START);
        write(queue, QUEUE_BLOCKS, descriptor);
        write(queue, QUEUE_TOP, top);
        write(queue, QUEUE_IS_UPD, is_upd);
        write(top, BLOCK_HEAD, 0u32);
        ptr::write_bytes(queue.add(QUEUE_PREFETCH), 0, PREFETCH_BYTES);
        write(queue, QUEUE_PREFETCH_HEAD, 0u8);
    }
}

#[inline]
unsafe fn queue_is_empty(queue: *mut u8) -> bool {
    unsafe {
        let first = read::<*mut u8>(queue, QUEUE_BLOCKS);
        first.is_null()
            || (read::<u32>(read::<*mut u8>(queue, QUEUE_TOP), BLOCK_HEAD) == 0
                && read::<*mut u8>(first, BDESC_LINK).is_null())
    }
}

unsafe fn transfer_upd_set(queue: *mut u8) {
    unsafe {
        if queue_is_empty(queue) {
            return;
        }
        let first = read::<*mut u8>(queue, QUEUE_BLOCKS);
        let mut tail = first;
        while !read::<*mut u8>(tail, BDESC_LINK).is_null() {
            tail = read(tail, BDESC_LINK);
        }
        write(queue, QUEUE_BLOCKS, ptr::null_mut::<u8>());
        write(queue, QUEUE_TOP, ptr::null_mut::<u8>());
        {
            let _guard = UpdSetGuard::acquire();
            let global = AtomicPtr::from_ptr(&raw mut upd_rem_set_block_list);
            write(tail, BDESC_LINK, global.load(Ordering::Relaxed));
            global.store(first, Ordering::Release);
        }
        init_queue(queue, true);
    }
}

unsafe fn push_entry(queue: *mut u8, entry: *const u8) {
    unsafe {
        let mut top = read::<*mut u8>(queue, QUEUE_TOP);
        if top.is_null() {
            barf(c"native remembered set: queue is not initialized".as_ptr());
        }
        let mut head = read::<u32>(top, BLOCK_HEAD) as usize;
        if head == MARK_QUEUE_BLOCK_ENTRIES_VALUE {
            if read::<bool>(queue, QUEUE_IS_UPD) {
                transfer_upd_set(queue);
            } else {
                let descriptor = allocGroup(MARK_QUEUE_BLOCKS_VALUE).cast::<u8>();
                let old = read::<*mut u8>(queue, QUEUE_BLOCKS);
                write(descriptor, BDESC_LINK, old);
                write(queue, QUEUE_BLOCKS, descriptor);
                let start = read::<*mut u8>(descriptor, BDESC_START);
                write(queue, QUEUE_TOP, start);
                write(start, BLOCK_HEAD, 0u32);
            }
            top = read(queue, QUEUE_TOP);
            head = 0;
        } else if head > MARK_QUEUE_BLOCK_ENTRIES_VALUE {
            barf(c"native remembered set: queue head exceeds block".as_ptr());
        }
        ptr::copy_nonoverlapping(
            entry,
            top.add(BLOCK_ENTRIES + head * ENTRY_BYTES),
            ENTRY_BYTES,
        );
        write(top, BLOCK_HEAD, (head + 1) as u32);
    }
}

// Note [Native update remembered set]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A capability owns its local queue. A full update queue publishes its block
// chain before it installs a new empty block. The global list lock gives the
// concurrent marker a complete chain. The allocator serializes block groups.

/// Initialize a GC mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initMarkQueue(queue: *mut u8) {
    unsafe { init_queue(queue, false) }
}

/// Initialize one capability's update remembered set.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingInitUpdRemSet(rem_set: *mut u8) {
    unsafe { init_queue(rem_set, true) }
}

/// Release every block in a mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeMarkQueue(queue: *mut u8) {
    unsafe {
        let mut descriptor = read::<*mut u8>(queue, QUEUE_BLOCKS);
        write(queue, QUEUE_BLOCKS, ptr::null_mut::<u8>());
        write(queue, QUEUE_TOP, ptr::null_mut::<u8>());
        while !descriptor.is_null() {
            let next = read::<*mut u8>(descriptor, BDESC_LINK);
            freeGroup(descriptor.cast());
            descriptor = next;
        }
    }
}

/// Append one mark queue entry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueuePush(queue: *mut u8, entry: *const u8) {
    unsafe { push_entry(queue, entry) }
}

/// Push a closure and its origin if it belongs to the nonmoving collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueuePushClosure(
    queue: *mut u8,
    closure: *mut u8,
    origin: *mut *mut u8,
) {
    unsafe {
        if is_nonmoving_or_static(closure) {
            let entry = [
                (closure.addr() & !TAG_MASK_VALUE) | MARK_CLOSURE_VALUE,
                origin.addr(),
            ];
            push_entry(queue, entry.as_ptr().cast());
        }
    }
}

/// Push a closure without an origin address.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure(queue, closure, ptr::null_mut()) }
}

/// Push a closure found during a young-generation collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueuePushClosureGC(queue: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure_(queue, closure) }
}

/// Add a root found during GC to the mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markQueueAddRoot(queue: *mut u8, root: *mut *mut u8) {
    unsafe { markQueuePushClosureGC(queue, root.read()) }
}

/// Transfer a capability's update queue to the global marker queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn nonmovingAddUpdRemSetBlocks(rem_set: *mut u8) {
    unsafe { transfer_upd_set(rem_set) }
}

/// Transfer the update queue at the end of a stop-the-world collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_flush_upd_rem_set(cap: *mut u8) {
    unsafe { transfer_upd_set(cap.add(CAP_UPD_REM_SET)) }
}

/// Record an overwritten pointer for nonmoving collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushClosure(cap: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure_(cap.add(CAP_UPD_REM_SET), closure) }
}

/// Record an overwritten pointer from an STG register table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushClosure_(reg: *mut u8, closure: *mut u8) {
    unsafe { updateRemembSetPushClosure(reg.sub(CAP_REG_OFFSET), closure) }
}

/// Atomically detach the global update block list for the marker.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_take_upd_rem_set_blocks() -> *mut u8 {
    let _guard = UpdSetGuard::acquire();
    unsafe {
        AtomicPtr::from_ptr(&raw mut upd_rem_set_block_list).swap(ptr::null_mut(), Ordering::AcqRel)
    }
}
