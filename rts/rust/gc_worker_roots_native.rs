#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

include!(env!("GC_WORKER_ROOTS_LAYOUT_RS"));

type RootVisitor = unsafe extern "C" fn(*mut c_void, *mut *mut u8);

unsafe extern "C" {
    static mut gc_threads: *mut *mut u8;
    static n_gc_threads: u32;
    static RtsFlags: u8;
    static mut gc_entry_mutex: u8;
    static mut gc_exit_mutex: u8;
    static mut gc_running_mutex: u8;
    static mut gc_entry_arrived_cv: u8;
    static mut gc_entry_start_now_cv: u8;
    static mut gc_exit_arrived_cv: u8;
    static mut gc_exit_leave_now_cv: u8;
    static mut gc_running_cv: u8;
    static mut n_gc_entered: isize;
    static mut n_gc_exited: isize;
    static mut gc_running_threads: usize;
    static work_stealing: bool;
    static major_gc: bool;
    static static_flag: u32;
    static mut mark_stack_bd: *mut u8;
    static mut mark_sp: *mut usize;
    fn pthread_self() -> usize;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_cond_wait(cond: *mut c_void, mutex: *mut c_void) -> c_int;
    fn pthread_cond_signal(cond: *mut c_void) -> c_int;
    fn pthread_cond_broadcast(cond: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
    fn stat_startGCWorker(cap: *mut u8, gct: *mut u8);
    fn stat_endGCWorker(cap: *mut u8, gct: *mut u8);
    fn markCapability(visitor: RootVisitor, user: *mut c_void, cap: *mut u8, prune_sparks: bool);
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    fn ghc_rust_gc_init_thread(gct: *mut u8);
    fn ghc_rust_gc_scavenge_capability_mut_lists(cap: *mut u8, gct: *mut u8);
    fn ghc_rust_gc_scavenge_static(gct: *mut u8);
    fn ghc_rust_gc_scavenge_mark_stack(gct: *mut u8);
    fn ghc_rust_gc_scavenge_find_work(gct: *mut u8) -> bool;
    fn ghc_rust_gc_collect_gct_blocks(gct: *mut u8);
    fn ghc_rust_gc_scavenge_block(gct: *mut u8, block: *mut u8);
    fn stealWSDeque(deque: *mut c_void) -> *mut c_void;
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
unsafe fn generation_count() -> usize {
    unsafe { read::<u32>((&raw const RtsFlags).cast(), FLAGS_GENERATIONS) as usize }
}

#[inline]
unsafe fn checked(result: c_int) {
    if result != 0 {
        unsafe { barf(c"GC worker synchronization failed".as_ptr()) };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn mark_root(user: *mut c_void, root: *mut *mut u8) {
    unsafe { ghc_rust_gc_evacuate_root(user.cast(), root) }
}

unsafe fn steal_block(gct: *mut u8) -> bool {
    unsafe {
        let me = read::<u32>(gct, GCT_THREAD_INDEX);
        for generation in (0..generation_count()).rev() {
            for index in 0..n_gc_threads {
                if index == me {
                    continue;
                }
                let other = gc_threads.add(index as usize).read();
                let workspace = other.add(GCT_GENS + generation * WORKSPACE_BYTES);
                let queue = read::<*mut c_void>(workspace, WS_TODO_Q);
                let block = stealWSDeque(queue).cast::<u8>();
                if !block.is_null() {
                    ghc_rust_gc_scavenge_block(gct, block);
                    return true;
                }
            }
        }
        false
    }
}

unsafe fn scavenge_local(gct: *mut u8) {
    unsafe {
        loop {
            loop {
                if major_gc
                    && read::<*mut u8>(gct, GCT_STATIC_OBJECTS).addr() != static_flag as usize
                {
                    ghc_rust_gc_scavenge_static(gct);
                }
                let mut mark_work = false;
                let block = mark_stack_bd;
                if !block.is_null()
                    && !((mark_sp.addr() & BLOCK_MASK_VALUE) == 0
                        && read::<*mut u8>(block, BDESC_LINK).is_null())
                {
                    ghc_rust_gc_scavenge_mark_stack(gct);
                    mark_work = true;
                }
                if ghc_rust_gc_scavenge_find_work(gct) || mark_work {
                    continue;
                }
                if work_stealing && steal_block(gct) {
                    continue;
                }
                break;
            }
            ghc_rust_gc_collect_gct_blocks(gct);

            let running_mutex = (&raw mut gc_running_mutex).cast();
            checked(pthread_mutex_lock(running_mutex));
            let previous =
                AtomicUsize::from_ptr(&raw mut gc_running_threads).fetch_sub(1, Ordering::SeqCst);
            if previous == 0 {
                barf(c"native GC worker: running count is zero".as_ptr());
            }
            let mut running = previous - 1;
            if running == 0 {
                checked(pthread_cond_broadcast((&raw mut gc_running_cv).cast()));
            } else if work_stealing {
                let any_work = gct.add(GCT_ANY_WORK).cast::<usize>();
                any_work.write(any_work.read().wrapping_add(1));
                checked(pthread_cond_wait(
                    (&raw mut gc_running_cv).cast(),
                    running_mutex,
                ));
                running = AtomicUsize::from_ptr(&raw mut gc_running_threads).load(Ordering::SeqCst);
            }
            checked(pthread_mutex_unlock(running_mutex));
            if !work_stealing || running == 0 {
                break;
            }
            AtomicUsize::from_ptr(&raw mut gc_running_threads).fetch_add(1, Ordering::SeqCst);
        }
    }
}

// Note [GC worker entry barriers]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The worker announces that it is ready before the leader starts collection.
// The worker records its statistics before it announces that it is done.
// The leader owns both barrier counters and resets each counter to zero.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn gcWorkerThread(cap: *mut u8) {
    unsafe {
        // The current collector uses sequential mark-stack and generation scans.
        // Do not run these scans with more than one GC thread.
        if n_gc_threads != 1 {
            barf(c"native GC worker: parallel GC is not supported".as_ptr());
        }
        let index = read::<u32>(cap, CAP_NO) as usize;
        let gct = gc_threads.add(index).read();
        write(gct, GCT_ID, pthread_self());
        stat_startGCWorker(cap, gct);

        AtomicUsize::from_ptr(gct.add(GCT_WAKEUP).cast())
            .store(GC_THREAD_STANDING_BY_VALUE, Ordering::SeqCst);
        let entry_mutex = (&raw mut gc_entry_mutex).cast();
        checked(pthread_mutex_lock(entry_mutex));
        AtomicIsize::from_ptr(&raw mut n_gc_entered).fetch_add(1, Ordering::SeqCst);
        checked(pthread_cond_signal((&raw mut gc_entry_arrived_cv).cast()));
        while AtomicIsize::from_ptr(&raw mut n_gc_entered).load(Ordering::SeqCst) != 0 {
            checked(pthread_cond_wait(
                (&raw mut gc_entry_start_now_cv).cast(),
                entry_mutex,
            ));
        }
        checked(pthread_mutex_unlock(entry_mutex));

        ghc_rust_gc_init_thread(gct);
        write(gct, GCT_EVAC_GEN, 0u32);
        markCapability(mark_root, gct.cast(), cap, true);
        ghc_rust_gc_scavenge_capability_mut_lists(cap, gct);

        scavenge_local(gct);
        stat_endGCWorker(cap, gct);

        let exit_mutex = (&raw mut gc_exit_mutex).cast();
        checked(pthread_mutex_lock(exit_mutex));
        AtomicUsize::from_ptr(gct.add(GCT_WAKEUP).cast())
            .store(GC_THREAD_WAITING_TO_CONTINUE_VALUE, Ordering::SeqCst);
        AtomicIsize::from_ptr(&raw mut n_gc_exited).fetch_add(1, Ordering::SeqCst);
        checked(pthread_cond_signal((&raw mut gc_exit_arrived_cv).cast()));
        while AtomicIsize::from_ptr(&raw mut n_gc_exited).load(Ordering::SeqCst) != 0 {
            checked(pthread_cond_wait(
                (&raw mut gc_exit_leave_now_cv).cast(),
                exit_mutex,
            ));
        }
        checked(pthread_mutex_unlock(exit_mutex));
    }
}
