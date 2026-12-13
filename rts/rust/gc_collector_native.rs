#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("GC_COLLECTOR_LAYOUT_RS"));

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

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut generations: *mut u8;
    static mut oldest_gen: *mut u8;
    static mut gc_threads: *mut *mut u8;
    #[cfg(ghc_rts_threaded)]
    static mut sm_mutex: u8;
    static mut N: u32;
    static mut major_gc: bool;
    static mut deadlock_detect_gc: bool;
    static mut unload_mark_needed: bool;
    static mut work_stealing: bool;
    static mut static_flag: u32;
    static mut prev_static_flag: u32;
    static mut n_gc_threads: u32;
    static mut gc_running_threads: usize;
    static stg_END_TSO_QUEUE_closure: u8;
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn blockUserSignals();
    fn unblockUserSignals();
    fn stat_startGC(cap: *mut u8, gct: *mut u8);
    fn stablePtrLock();
    fn stablePtrUnlock();
    #[cfg(ghc_rts_threaded)]
    fn nonmovingConcurrentMarkIsRunning() -> bool;
    fn prepareUnloadCheck() -> bool;
    fn checkUnload();
    fn deferMBlockFreeing();
    fn commitMBlockFreeing();
    fn collectFreshWeakPtrs();
    fn markCAFs(visitor: RootVisitor, user: *mut c_void);
    fn markCapability(visitor: RootVisitor, user: *mut c_void, cap: *mut u8, prune_sparks: bool);
    fn markWeakPtrList();
    fn initWeakForGC();
    fn markStablePtrTable(visitor: RootVisitor, user: *mut c_void);
    fn rememberOldStableNameAddresses();
    fn traverseWeakPtrList(dead: *mut *mut u8, resurrected: *mut *mut u8) -> bool;
    fn gcStableNameTable();
    #[cfg(ghc_rts_threaded)]
    fn pruneSparkQueue(nonmoving_mark_finished: bool, cap: *mut u8);
    fn updateStableNameTable(full: bool);
    fn scheduleFinalizers(cap: *mut u8, dead: *mut u8);
    fn resurrectThreads(threads: *mut u8);

    // These are mandatory collector phases with no native provider yet.
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, root: *mut *mut u8);
    fn ghc_rust_gc_collect_pinned_blocks(major: bool);
    fn ghc_rust_gc_prepare_collected_generation(generation: *mut u8);
    fn ghc_rust_gc_prepare_uncollected_generation(generation: *mut u8);
    fn ghc_rust_gc_init_thread(gct: *mut u8);
    fn ghc_rust_gc_prepare_mark_stack(major: bool);
    fn ghc_rust_gc_scavenge_capability_mut_lists(cap: *mut u8, gct: *mut u8);
    fn ghc_rust_gc_scavenge_until_done(gct: *mut u8);
    fn ghc_rust_gc_compact_or_sweep(gct: *mut u8, dead: *mut *mut u8, resurrected: *mut *mut u8);
    fn ghc_rust_gc_finish_generations(
        config: GcConfig,
        cap: *mut u8,
        gct: *mut u8,
        dead: *mut *mut u8,
        resurrected: *mut *mut u8,
    );
    fn ghc_rust_gc_heap_census();
    fn ghc_rust_gc_return_memory(config: GcConfig, cap: *mut u8, gct: *mut u8);
    fn ghc_rust_gc_finish_stats(cap: *mut u8, gct: *mut u8);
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
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

#[cfg(ghc_rts_threaded)]
unsafe fn lock_storage() {
    if unsafe { pthread_mutex_lock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"native GC: storage mutex lock failed".as_ptr()) };
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn unlock_storage() {
    if unsafe { pthread_mutex_unlock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"native GC: storage mutex unlock failed".as_ptr()) };
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn lock_storage() {}

#[cfg(not(ghc_rts_threaded))]
unsafe fn unlock_storage() {}

unsafe extern "C" fn mark_root(user: *mut c_void, root: *mut *mut u8) {
    unsafe { ghc_rust_gc_evacuate_root(user.cast(), root) }
}

// Note [Native sequential GC root order]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Root visitors update closure fields in place. The collector scans mutable
// lists before CAF, capability, weak, and stable-pointer roots. It repeats
// scavenging after each weak-pointer traversal that finds more live objects.

/// Collect one generation with a single GC thread.
///
/// # Safety
///
/// The caller must own every capability. Each imported collector phase must
/// preserve the GC thread and heap invariants before it returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn GarbageCollect(mut config: GcConfig, cap: *mut u8, _idle: *mut bool) {
    unsafe {
        if config.parallel {
            barf(c"native GC: parallel collection requested".as_ptr());
        }
        let signal_handlers = flag::<bool>(FLAGS_SIGNAL_HANDLERS);
        lock_storage();
        if signal_handlers {
            blockUserSignals();
        }
        let gct = AtomicPtr::from_ptr(gc_threads.add(read::<u32>(cap, CAP_NO) as usize))
            .load(Ordering::Relaxed);
        stat_startGC(cap, gct);
        stablePtrLock();

        let mut collection = config.collect_gen;
        let generations_count = flag::<u32>(FLAGS_GENERATIONS);
        let nonmoving = flag::<bool>(FLAGS_NONMOVING);
        let mut major = collection == generations_count.wrapping_sub(1);
        #[cfg(ghc_rts_threaded)]
        if major && nonmoving && nonmovingConcurrentMarkIsRunning() {
            collection = collection.wrapping_sub(1);
            config.collect_gen = collection;
            major = false;
        }
        AtomicU32::from_ptr(&raw mut N).store(collection, Ordering::Relaxed);
        AtomicBool::from_ptr(&raw mut major_gc).store(major, Ordering::Relaxed);
        AtomicBool::from_ptr(&raw mut deadlock_detect_gc)
            .store(config.deadlock_detect, Ordering::Relaxed);
        if major && !nonmoving {
            let old = static_flag;
            prev_static_flag = old;
            static_flag = if old as usize == STATIC_FLAG_A_VALUE {
                STATIC_FLAG_B_VALUE as u32
            } else {
                STATIC_FLAG_A_VALUE as u32
            };
            unload_mark_needed = prepareUnloadCheck();
        } else {
            unload_mark_needed = false;
        }
        AtomicU32::from_ptr(&raw mut n_gc_threads).store(1, Ordering::Relaxed);
        AtomicBool::from_ptr(&raw mut work_stealing).store(false, Ordering::Relaxed);
        AtomicUsize::from_ptr(&raw mut gc_running_threads).store(0, Ordering::SeqCst);

        deferMBlockFreeing();
        collectFreshWeakPtrs();
        ghc_rust_gc_collect_pinned_blocks(major);
        for index in 0..generations_count as usize {
            let generation = generations.add(index * GEN_BYTES);
            if index <= collection as usize {
                ghc_rust_gc_prepare_collected_generation(generation);
            } else {
                ghc_rust_gc_prepare_uncollected_generation(generation);
            }
        }
        ghc_rust_gc_init_thread(gct);
        ghc_rust_gc_prepare_mark_stack(major);

        AtomicUsize::from_ptr(&raw mut gc_running_threads).store(1, Ordering::SeqCst);
        let cap_count = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        for index in 0..cap_count {
            ghc_rust_gc_scavenge_capability_mut_lists(cap_at(index), gct);
        }
        write(gct, GCT_EVAC_GEN, 0u32);
        markCAFs(mark_root, gct.cast());
        write(gct, GCT_EVAC_GEN, 0u32);
        for index in 0..cap_count {
            markCapability(mark_root, gct.cast(), cap_at(index), true);
        }
        markWeakPtrList();
        initWeakForGC();
        markStablePtrTable(mark_root, gct.cast());
        rememberOldStableNameAddresses();
        ghc_rust_gc_scavenge_until_done(gct);

        let mut dead = ptr::null_mut::<u8>();
        let mut resurrected = ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut();
        AtomicBool::from_ptr(&raw mut work_stealing).store(false, Ordering::Relaxed);
        while traverseWeakPtrList(&raw mut dead, &raw mut resurrected) {
            AtomicUsize::from_ptr(&raw mut gc_running_threads).store(1, Ordering::SeqCst);
            ghc_rust_gc_scavenge_until_done(gct);
        }
        gcStableNameTable();
        #[cfg(ghc_rts_threaded)]
        for index in 0..cap_count {
            pruneSparkQueue(false, cap_at(index));
        }
        let oldest_mark = read::<i32>(oldest_gen, GEN_MARK) != 0;
        if major && oldest_mark {
            ghc_rust_gc_compact_or_sweep(gct, &raw mut dead, &raw mut resurrected);
        }
        ghc_rust_gc_finish_generations(config, cap, gct, &raw mut dead, &raw mut resurrected);
        updateStableNameTable(major);
        stablePtrUnlock();
        if major && !nonmoving {
            checkUnload();
        }
        unlock_storage();
        scheduleFinalizers(cap, dead);
        lock_storage();
        if config.do_heap_census {
            unlock_storage();
            ghc_rust_gc_heap_census();
            lock_storage();
        }
        unlock_storage();
        resurrectThreads(resurrected);
        lock_storage();
        commitMBlockFreeing();
        if major {
            ghc_rust_gc_return_memory(config, cap, gct);
        }
        ghc_rust_gc_finish_stats(cap, gct);
        if signal_handlers {
            unblockUserSignals();
        }
        unlock_storage();
    }
}
