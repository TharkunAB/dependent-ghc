#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{
    AtomicBool, AtomicI32, AtomicPtr, AtomicU16, AtomicU32, AtomicUsize, Ordering,
};

include!(env!("SCHEDULE_GC_LAYOUT_RS"));

#[repr(C)]
struct GcConfig {
    collect_gen: u32,
    do_heap_census: bool,
    overflow_gc: bool,
    deadlock_detect: bool,
    nonconcurrent: bool,
    parallel: bool,
}

const _: [(); GC_CONFIG_SIZE] = [(); size_of::<GcConfig>()];

#[repr(C)]
struct PendingSync {
    sync_type: u32,
    idle: *mut bool,
    task: *mut u8,
}

#[repr(C)]
struct RunQueueLayout {
    head_offset: usize,
    tail_offset: usize,
    count_offset: usize,
    prev_offset: usize,
    link_offset: usize,
    end: *mut c_void,
}

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static RtsFlags: u8;
    static n_capabilities: u32;
    static enabled_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut pending_sync: *mut PendingSync;
    static mut sched_state: usize;
    static mut performHeapProfile: bool;
    static mut heap_overflow: bool;
    static mut allocated_bytes_at_heapoverflow: u64;
    static mblocks_allocated: usize;
    static mut g0: *mut u8;
    static large_alloc_lim: usize;
    static mut ghc_hs_iface: *mut u8;
    fn barf(format: *const c_char, ...) -> !;
    fn calcNeeded(force_major: bool, blocks_needed: *mut usize) -> usize;
    fn interruptAllCapabilities();
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn yieldCapability(cap: *mut *mut u8, task: *mut u8, gc_allowed: bool) -> bool;
    fn releaseCapability(cap: *mut u8);
    fn deleteAllThreads();
    fn discardElements(deque: *mut u8);
    fn migrateThread(from: *mut u8, tso: *mut u8, to: *mut u8);
    fn doIdleGCWork(cap: *mut u8, all: bool) -> bool;
    fn GarbageCollect(config: GcConfig, cap: *mut u8, idle_cap: *mut bool);
    fn notifyIdleGcDone(deadlock_detect: bool);
    fn getTopHandlerThread() -> *mut u8;
    fn getAllocations() -> u64;
    fn throwToSelf(cap: *mut u8, tso: *mut u8, exception: *mut u8);
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut u8;
    fn stgFree(pointer: *mut u8);
    fn allocGroupOnNode_lock(node: u32, blocks: usize) -> *mut u8;
    fn getNewNursery(cap: *mut u8) -> bool;
    fn appendToRunQueue(cap: *mut u8, tso: *mut u8);
    fn pushOnRunQueue(cap: *mut u8, tso: *mut u8);
    fn createSparkThread(cap: *mut u8);
    fn ghc_rust_pop_run_queue(cap: *mut u8, tso: *mut u8, layout: *const RunQueueLayout)
    -> *mut u8;
    fn ghc_rust_schedule_signal_sync_finished();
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
unsafe fn flags<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

#[inline]
fn end_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
fn run_queue_layout() -> RunQueueLayout {
    RunQueueLayout {
        head_offset: CAP_RUN_HD,
        tail_offset: CAP_RUN_TL,
        count_offset: CAP_N_RUN,
        prev_offset: TSO_PREV,
        link_offset: TSO_LINK,
        end: end_queue().cast(),
    }
}

#[inline]
unsafe fn spark_count(cap: *mut u8) -> usize {
    unsafe {
        let pool = read::<*mut u8>(cap, CAP_SPARKS);
        let top = AtomicUsize::from_ptr(pool.add(SPARK_TOP).cast()).load(Ordering::Acquire);
        let bottom = AtomicUsize::from_ptr(pool.add(SPARK_BOTTOM).cast()).load(Ordering::Acquire);
        (bottom as isize).wrapping_sub(top as isize).max(0) as usize
    }
}

#[inline]
fn scheduler_state() -> usize {
    unsafe { AtomicUsize::from_ptr(&raw mut sched_state).load(Ordering::SeqCst) }
}

#[inline]
fn set_scheduler_state(state: usize) {
    unsafe { AtomicUsize::from_ptr(&raw mut sched_state).store(state, Ordering::SeqCst) }
}

/// Decide whether the next collection needs a heap census.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_need_heap_profile(ready_to_gc: bool) -> bool {
    unsafe {
        AtomicBool::from_ptr(&raw mut performHeapProfile).load(Ordering::Relaxed)
            || (flags::<i64>(FLAGS_HEAP_PROFILE_INTERVAL) == 0
                && flags::<u32>(FLAGS_DO_HEAP_PROFILE) != 0
                && ready_to_gc)
    }
}

/// Start a spark thread if any capability has pending sparks.
///
/// # Safety
///
/// The current Task must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_activate_spark(cap: *mut u8) {
    unsafe {
        if read::<bool>(cap, CAP_DISABLED) {
            return;
        }
        let count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        for index in 0..count {
            if spark_count(cap_at(index)) != 0 {
                createSparkThread(cap);
                return;
            }
        }
    }
}

#[inline]
unsafe fn want_gc(cap: *mut u8) -> bool {
    unsafe {
        let nursery = read::<*mut u8>(cap, CAP_CURRENT_NURSERY);
        (read::<*mut u8>(nursery, BDESC_LINK).is_null() && !getNewNursery(cap))
            || AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
                >= large_alloc_lim
    }
}

/// Put a TSO back on the run queue after a heap overflow.
///
/// # Safety
///
/// The current Task must own `cap` and `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_handle_heap_overflow(
    cap: *mut u8,
    tso: *mut u8,
) -> bool {
    unsafe {
        let context = AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast());
        if read::<*mut u8>(cap, CAP_HPLIM).is_null() || context.load(Ordering::Relaxed) != 0 {
            context.store(0, Ordering::Relaxed);
            appendToRunQueue(cap, tso);
        } else {
            pushOnRunQueue(cap, tso);
        }

        let allocated = read::<usize>(cap, CAP_HPALLOC);
        if allocated > BLOCK_BYTES {
            let blocks = allocated.wrapping_add(BLOCK_BYTES - 1) & !(BLOCK_BYTES - 1);
            let blocks = blocks / BLOCK_BYTES;
            if blocks > BLOCKS_PER_MBLOCK_VALUE {
                barf(c"native scheduler: allocation exceeds one megablock".as_ptr());
            }
            let current = read::<*mut u8>(cap, CAP_CURRENT_NURSERY);
            let nursery = read::<*mut u8>(cap, CAP_NURSERY);
            if !read::<*mut u8>(current, BDESC_LINK).is_null()
                || read::<usize>(nursery, NURSERY_N_BLOCKS) == 1
            {
                let new_block = allocGroupOnNode_lock(read(cap, CAP_NODE), blocks);
                let old_count = read::<usize>(nursery, NURSERY_N_BLOCKS);
                write(nursery, NURSERY_N_BLOCKS, old_count.wrapping_add(blocks));
                let next = read::<*mut u8>(current, BDESC_LINK);
                write(new_block, BDESC_LINK, next);
                write(new_block, BDESC_BACK, current);
                if !next.is_null() {
                    write(next, BDESC_BACK, new_block);
                }
                write(current, BDESC_LINK, new_block);
                let generation = g0;
                let gen_no = read::<u32>(generation, GEN_NO) as u16;
                for index in 0..blocks {
                    let descriptor = new_block.add(index * BDESC_SIZE);
                    AtomicPtr::from_ptr(descriptor.add(BDESC_GEN).cast())
                        .store(generation, Ordering::Relaxed);
                    AtomicU16::from_ptr(descriptor.add(BDESC_GEN_NO).cast())
                        .store(gen_no, Ordering::Relaxed);
                    AtomicU16::from_ptr(descriptor.add(BDESC_DEST_NO).cast())
                        .store(gen_no, Ordering::Relaxed);
                    let start = read::<*mut usize>(descriptor, BDESC_START);
                    write(descriptor, BDESC_FREE, start);
                    write(descriptor, BDESC_FLAGS, 0u16);
                }
                let start = read::<*mut usize>(current, BDESC_START);
                let free = read::<*mut usize>(current, BDESC_FREE);
                let used = free.offset_from(start) as u64;
                let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
                write(cap, CAP_TOTAL_ALLOCATED, total.wrapping_add(used));
                write(cap, CAP_CURRENT_NURSERY, new_block);
                return false;
            }
        }
        want_gc(cap)
    }
}

#[inline]
fn blocks_to_mblocks(blocks: usize) -> usize {
    let bytes = blocks
        .wrapping_sub(BLOCKS_PER_MBLOCK_VALUE)
        .wrapping_mul(BLOCK_BYTES);
    1 + (bytes.wrapping_add(MBLOCK_BYTES - 1) & !(MBLOCK_BYTES - 1)) / MBLOCK_BYTES
}

#[inline]
fn mod_index(index: usize, count: usize) -> usize {
    match index.checked_rem(count) {
        Some(value) => value,
        None => unsafe { barf(c"native scheduler GC: no enabled capabilities".as_ptr()) },
    }
}

unsafe fn acquire_all_capabilities(cap: *mut u8, task: *mut u8, count: usize) {
    unsafe {
        for index in 0..count {
            let mut other = cap_at(index);
            if other != cap {
                write(task, TASK_CAP, other);
                waitForCapability(&raw mut other, task);
                if read::<u32>(other, CAP_NO) as usize != index {
                    barf(c"native scheduler GC: acquired wrong capability".as_ptr());
                }
            }
        }
        write(task, TASK_CAP, cap);
    }
}

unsafe fn release_all_capabilities(cap: *mut u8, task: *mut u8, count: usize) {
    unsafe {
        for index in 0..count {
            let other = cap_at(index);
            if other != cap {
                write(task, TASK_CAP, other);
                releaseCapability(other);
            }
        }
        write(task, TASK_CAP, cap);
    }
}

unsafe fn migrate_disabled_threads(cap: *mut u8, count: usize) {
    unsafe {
        let enabled = AtomicU32::from_ptr(ptr::addr_of!(enabled_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        for index in enabled..count {
            let from = cap_at(index);
            if from == cap {
                continue;
            }
            let to = cap_at(mod_index(index, enabled));
            while read::<*mut u8>(from, CAP_RUN_HD) != end_queue() {
                let head = read::<*mut u8>(from, CAP_RUN_HD);
                let tso = ghc_rust_pop_run_queue(from, head, &run_queue_layout());
                migrateThread(from, tso, to);
                let bound = read::<*mut u8>(tso, TSO_BOUND);
                if !bound.is_null() {
                    let bound_task = read::<*mut u8>(bound, INCALL_TASK);
                    write(bound_task, TASK_CAP, to);
                }
            }
        }
    }
}

unsafe fn discard_all_sparks(count: usize) {
    unsafe {
        for index in 0..count {
            let cap = cap_at(index);
            let gcd = read::<usize>(cap, CAP_SPARK_GCD);
            write(cap, CAP_SPARK_GCD, gcd.wrapping_add(spark_count(cap)));
            discardElements(read(cap, CAP_SPARKS));
        }
    }
}

// Note [Sequential native scheduler GC]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The first native scheduler uses a sequential collection for every GC.
// The Task publishes a sync request and acquires all capabilities before
// calling GarbageCollect. This keeps collector ownership correct without
// parallel scavenging or idle-capability coordination.

/// Synchronize capabilities and run a sequential collection.
///
/// # Safety
///
/// `task` must own `*cap_slot`. The returned slot remains owned by it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_do_gc(
    cap_slot: *mut *mut u8,
    task: *mut u8,
    force_major: bool,
    overflow: bool,
    deadlock: bool,
    nonconcurrent: bool,
) {
    unsafe {
        if scheduler_state() == SCHED_SHUTTING_DOWN_VALUE {
            return;
        }
        let heap_census = ghc_rust_schedule_need_heap_profile(true);
        let max_heap = flags::<u32>(FLAGS_MAX_HEAP) as usize;
        let mblock_overflow = max_heap != 0 && mblocks_allocated > blocks_to_mblocks(max_heap);
        let collect_gen = calcNeeded(
            force_major || heap_census || mblock_overflow,
            ptr::null_mut(),
        );
        let major = collect_gen == flags::<u32>(FLAGS_GENERATIONS).wrapping_sub(1) as usize;

        let mut cap = cap_slot.read();
        let mut count: usize;
        let mut idle: *mut bool;
        let mut sync = PendingSync {
            sync_type: SYNC_GC_SEQ_VALUE as u32,
            idle: ptr::null_mut(),
            task,
        };
        loop {
            count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
                .load(Ordering::Relaxed) as usize;
            idle = stgMallocBytes(count, c"scheduleDoGC".as_ptr()).cast();
            if idle.is_null() {
                barf(c"native scheduler GC: idle array allocation failed".as_ptr());
            }
            for index in 0..count {
                idle.add(index)
                    .write(read::<bool>(cap_at(index), CAP_DISABLED));
            }
            sync.idle = idle;
            match AtomicPtr::from_ptr(&raw mut pending_sync).compare_exchange(
                ptr::null_mut(),
                &raw mut sync,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(previous) => {
                    let previous_type = read::<u32>(previous.cast(), SYNC_TYPE);
                    while !AtomicPtr::from_ptr(&raw mut pending_sync)
                        .load(Ordering::SeqCst)
                        .is_null()
                    {
                        yieldCapability(cap_slot, task, true);
                    }
                    cap = cap_slot.read();
                    stgFree(idle.cast());
                    if (previous_type == SYNC_GC_SEQ_VALUE as u32
                        || previous_type == SYNC_GC_PAR_VALUE as u32)
                        && !(scheduler_state() == SCHED_INTERRUPTING_VALUE && force_major)
                    {
                        return;
                    }
                    if scheduler_state() == SCHED_SHUTTING_DOWN_VALUE {
                        return;
                    }
                }
            }
        }

        interruptAllCapabilities();
        acquire_all_capabilities(cap, task, count);
        loop {
            if scheduler_state() == SCHED_INTERRUPTING_VALUE && major {
                deleteAllThreads();
                discard_all_sparks(count);
                set_scheduler_state(SCHED_SHUTTING_DOWN_VALUE);
            }
            migrate_disabled_threads(cap, count);
            doIdleGCWork(cap, true);
            AtomicPtr::from_ptr(&raw mut pending_sync).store(ptr::null_mut(), Ordering::Relaxed);
            ghc_rust_schedule_signal_sync_finished();
            GarbageCollect(
                GcConfig {
                    collect_gen: collect_gen as u32,
                    do_heap_census: heap_census,
                    overflow_gc: overflow,
                    deadlock_detect: deadlock,
                    nonconcurrent,
                    parallel: false,
                },
                cap,
                idle,
            );
            if scheduler_state() == SCHED_SHUTTING_DOWN_VALUE {
                doIdleGCWork(cap, true);
            }
            notifyIdleGcDone(deadlock);
            if heap_census {
                AtomicBool::from_ptr(&raw mut performHeapProfile).store(false, Ordering::Relaxed);
            }
            if heap_overflow && scheduler_state() == 0 {
                let main = getTopHandlerThread();
                if main.is_null() {
                    set_scheduler_state(SCHED_INTERRUPTING_VALUE);
                    continue;
                }
                heap_overflow = false;
                let allocated = getAllocations();
                let previous = allocated_bytes_at_heapoverflow;
                if previous == 0
                    || flags::<usize>(FLAGS_HEAP_GRACE) < allocated.wrapping_sub(previous) as usize
                {
                    allocated_bytes_at_heapoverflow = allocated;
                    let exception = read::<*mut u8>(ghc_hs_iface, IFACE_HEAP_OVERFLOW);
                    throwToSelf(cap, main, exception);
                }
            }
            break;
        }
        stgFree(idle.cast());
        release_all_capabilities(cap, task, count);
    }
}
