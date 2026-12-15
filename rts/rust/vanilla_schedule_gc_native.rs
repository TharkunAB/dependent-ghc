#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

#[repr(C)]
#[derive(Clone, Copy)]
struct GcConfig {
    collect_gen: u32,
    do_heap_census: bool,
    overflow_gc: bool,
    deadlock_detect: bool,
    nonconcurrent: bool,
    parallel: bool,
}

const _: [(); GC_CONFIG_SIZE] = [(); size_of::<GcConfig>()];

unsafe extern "C" {
    static RtsFlags: u8;
    static sched_state: AtomicUsize;
    static mut performHeapProfile: bool;
    static mut heap_overflow: bool;
    static mut allocated_bytes_at_heapoverflow: u64;
    static mblocks_allocated: usize;
    static mut ghc_hs_iface: *mut u8;
    fn calcNeeded(force_major: bool, blocks_needed: *mut usize) -> usize;
    fn newBoundTask() -> *mut u8;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn exitMyTask();
    fn deleteAllThreads();
    fn doIdleGCWork(cap: *mut u8, all: bool) -> bool;
    fn GarbageCollect(config: GcConfig, cap: *mut u8, idle: *mut bool);
    fn notifyIdleGcDone(deadlock_detect: bool);
    fn getTopHandlerThread() -> *mut c_void;
    fn getAllocations() -> u64;
    fn throwToSelf(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn blocks_to_mblocks(blocks: usize) -> usize {
    let bytes = blocks
        .wrapping_sub(BLOCKS_PER_MBLOCK_VALUE)
        .wrapping_mul(BLOCK_BYTES);
    1 + (bytes.wrapping_add(MBLOCK_BYTES - 1) & !(MBLOCK_BYTES - 1)) / MBLOCK_BYTES
}

/// Return true when the next collection needs a heap census.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_need_heap_profile(ready_to_gc: bool) -> bool {
    unsafe {
        AtomicBool::from_ptr(&raw mut performHeapProfile).load(Ordering::Relaxed)
            || (read::<i64>(&raw const RtsFlags, FLAGS_HEAP_PROFILE_INTERVAL) == 0
                && read::<u32>(&raw const RtsFlags, FLAGS_DO_HEAP_PROFILE) != 0
                && ready_to_gc)
    }
}

// Note [Vanilla GC ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The single Task already owns the only capability. No global capability
// synchronization is needed before collection. The final major collection
// deletes all remaining threads before it scans the heap.

/// Collect a generation for the single-capability RTS.
///
/// # Safety
///
/// `cap_slot` must point to the sole capability, owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_do_gc(
    cap_slot: *mut *mut u8,
    _task: *mut u8,
    force_major: bool,
    overflow: bool,
    deadlock: bool,
    nonconcurrent: bool,
) {
    unsafe {
        if sched_state.load(Ordering::SeqCst) == SCHED_SHUTTING_DOWN_VALUE {
            return;
        }
        let census = ghc_rust_schedule_need_heap_profile(true);
        let max_heap = read::<u32>(&raw const RtsFlags, FLAGS_MAX_HEAP) as usize;
        let mblock_overflow = max_heap != 0 && mblocks_allocated > blocks_to_mblocks(max_heap);
        let mut collection = calcNeeded(force_major || census || mblock_overflow, ptr::null_mut());
        let count = read::<u32>(&raw const RtsFlags, FLAGS_GENERATIONS) as usize;
        let cap = cap_slot.read();
        loop {
            let major = collection == count - 1;
            if sched_state.load(Ordering::SeqCst) == SCHED_INTERRUPTING_VALUE && major {
                deleteAllThreads();
                sched_state.store(SCHED_SHUTTING_DOWN_VALUE, Ordering::SeqCst);
            }
            doIdleGCWork(cap, true);
            GarbageCollect(
                GcConfig {
                    collect_gen: collection as u32,
                    do_heap_census: census,
                    overflow_gc: overflow,
                    deadlock_detect: deadlock,
                    nonconcurrent,
                    parallel: false,
                },
                cap,
                ptr::null_mut(),
            );
            if sched_state.load(Ordering::SeqCst) == SCHED_SHUTTING_DOWN_VALUE {
                doIdleGCWork(cap, true);
            }
            notifyIdleGcDone(deadlock);
            if census {
                AtomicBool::from_ptr(&raw mut performHeapProfile).store(false, Ordering::Relaxed);
            }
            if heap_overflow && sched_state.load(Ordering::SeqCst) == 0 {
                let main = getTopHandlerThread();
                if main.is_null() {
                    sched_state.store(SCHED_INTERRUPTING_VALUE, Ordering::SeqCst);
                    collection = count - 1;
                    continue;
                }
                heap_overflow = false;
                let allocated = getAllocations();
                let previous = allocated_bytes_at_heapoverflow;
                if previous == 0
                    || read::<usize>(&raw const RtsFlags, FLAGS_HEAP_GRACE)
                        < allocated.wrapping_sub(previous) as usize
                {
                    allocated_bytes_at_heapoverflow = allocated;
                    let exception = read::<*mut u8>(ghc_hs_iface, IFACE_HEAP_OVERFLOW);
                    throwToSelf(cap.cast(), main, exception.cast());
                }
            }
            break;
        }
    }
}

unsafe fn perform_gc(force_major: bool, deadlock: bool, nonconcurrent: bool) {
    unsafe {
        let task = newBoundTask();
        let mut cap = ptr::null_mut();
        waitForCapability(&raw mut cap, task);
        ghc_rust_schedule_do_gc(
            &raw mut cap,
            task,
            force_major,
            false,
            deadlock,
            nonconcurrent,
        );
        exitMyTask();
    }
}

/// Request a collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performGC() {
    unsafe { perform_gc(false, false, false) }
}

/// Request a major collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performMajorGC() {
    unsafe { perform_gc(true, false, false) }
}

/// Request a blocking major collection from a C callout.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performBlockingMajorGC() {
    unsafe { perform_gc(true, false, true) }
}

/// Request a major collection with deadlock detection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn performDeadlockDetection() {
    unsafe { perform_gc(true, true, false) }
}
