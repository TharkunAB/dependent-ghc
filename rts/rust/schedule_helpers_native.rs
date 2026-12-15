#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("SCHEDULE_HELPERS_LAYOUT_RS"));

#[repr(C)]
struct PutMVar {
    mvar: *mut c_void,
    value: *mut c_void,
    link: *mut PutMVar,
}

#[unsafe(no_mangle)]
pub static mut allocLimitKill: bool = true;
#[unsafe(no_mangle)]
pub static mut allocLimitRunHook: bool = false;

/// Configure allocation-limit handling for scheduler Tasks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setAllocLimitKill(should_kill: bool, should_hook: bool) {
    unsafe {
        allocLimitKill = should_kill;
        allocLimitRunHook = should_hook;
    }
}

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_NO_TREC_closure: u8;
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut pending_sync: *mut u8;
    static mut sched_state: usize;
    static mut g0: *mut u8;
    static large_alloc_lim: usize;
    static mut ghc_hs_iface: *mut u8;
    fn getNewNursery(cap: *mut c_void) -> bool;
    fn pthread_mutex_trylock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
    fn executeMessage(cap: *mut c_void, message: *mut c_void);
    fn performTryPutMVar(cap: *mut c_void, mvar: *mut c_void, value: *mut c_void) -> bool;
    fn deRefStablePtr(handle: *mut c_void) -> *mut c_void;
    fn freeStablePtr(handle: *mut c_void);
    fn stgFree(pointer: *mut c_void);
    fn doIdleGCWork(cap: *mut c_void, all: bool) -> bool;
    fn yieldCapability(cap: *mut *mut u8, task: *mut c_void, gc_allowed: bool) -> bool;
    fn tryGrabCapability(cap: *mut c_void, task: *mut c_void) -> bool;
    fn releaseCapability(cap: *mut c_void);
    fn releaseAndWakeupCapability(cap: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn setTSOLink(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
    fn setTSOPrev(cap: *mut c_void, tso: *mut c_void, target: *mut c_void);
    fn stmValidateNestOfTransactions(
        cap: *mut c_void,
        trec: *mut c_void,
        optimistic: c_int,
    ) -> c_int;
    fn throwToSingleThreaded_(
        cap: *mut c_void,
        tso: *mut c_void,
        exception: *mut c_void,
        stop_at_atomically: bool,
    );
    fn throwToSelf(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
    fn rts_apply(cap: *mut c_void, function: *mut c_void, argument: *mut c_void) -> *mut c_void;
    fn createIOThread(cap: *mut c_void, stack_words: usize, action: *mut c_void) -> *mut c_void;
    fn setThreadLabel(cap: *mut c_void, tso: *mut c_void, label: *mut c_char);
    fn pushOnRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn deleteThread(tso: *mut c_void);
    fn malloc(bytes: usize) -> *mut c_void;
    fn free(pointer: *mut c_void);

    fn ghc_rust_schedule_do_gc(
        cap: *mut *mut u8,
        task: *mut c_void,
        force_major: bool,
        overflow: bool,
        deadlock: bool,
        nonconcurrent: bool,
    );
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
unsafe fn load_ptr(base: *mut u8, offset: usize, ordering: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).load(ordering) }
}

#[inline]
unsafe fn store_ptr(base: *mut u8, offset: usize, value: *mut u8, ordering: Ordering) {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).store(value, ordering) }
}

#[inline]
fn end_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn flags<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn iface_closure(offset: usize) -> *mut u8 {
    unsafe { read(ghc_hs_iface, offset) }
}

#[inline]
unsafe fn inbox_empty(cap: *mut u8) -> bool {
    unsafe {
        load_ptr(cap, CAP_INBOX, Ordering::Relaxed) == end_queue()
            && load_ptr(cap, CAP_PUT_MVARS, Ordering::Relaxed).is_null()
    }
}

#[inline]
unsafe fn run_queue_empty(cap: *mut u8) -> bool {
    unsafe { read::<*mut u8>(cap, CAP_RUN_HD) == end_queue() }
}

#[inline]
unsafe fn want_gc(cap: *mut u8) -> bool {
    unsafe {
        let nursery = read::<*mut u8>(cap, CAP_NURSERY);
        (read::<*mut u8>(nursery, BDESC_LINK).is_null() && !getNewNursery(cap.cast()))
            || AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
                >= large_alloc_lim
    }
}

// Note [Native scheduler inbox]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The capability lock transfers each inbox list to this Task. Release the
// lock before executing messages. Another Task can then publish more work.

// Note [Native external putMVar queue]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The queue record has the same layout as PutMVar in rts_api.rs. Both fields
// are stable pointers. Resolve the value after acquiring a capability, then
// release both handles after the putMVar attempt.

/// Drain messages and putMVar requests from the owned capability.
///
/// # Safety
///
/// The current Task must own `*cap_slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_process_inbox(cap_slot: *mut *mut u8) {
    unsafe {
        let mut cap = cap_slot.read();
        while !inbox_empty(cap) {
            if want_gc(cap) {
                let task = read::<*mut u8>(cap, CAP_RUNNING_TASK);
                ghc_rust_schedule_do_gc(cap_slot, task.cast(), false, false, false, false);
                cap = cap_slot.read();
            }
            if pthread_mutex_trylock(cap.add(CAP_LOCK).cast()) != 0 {
                return;
            }
            let mut message = read::<*mut u8>(cap, CAP_INBOX);
            let mut put = read::<*mut u8>(cap, CAP_PUT_MVARS);
            write(cap, CAP_INBOX, end_queue());
            write(cap, CAP_PUT_MVARS, ptr::null_mut::<u8>());
            if pthread_mutex_unlock(cap.add(CAP_LOCK).cast()) != 0 {
                barf(c"native scheduler inbox: mutex unlock failed".as_ptr());
            }
            while message != end_queue() {
                let next = read::<*mut u8>(message, MESSAGE_LINK);
                executeMessage(cap.cast(), message.cast());
                message = next;
            }
            while !put.is_null() {
                let entry = put.cast::<PutMVar>();
                let next = (*entry).link.cast::<u8>();
                let handle = (*entry).mvar;
                let value = (*entry).value;
                performTryPutMVar(cap.cast(), deRefStablePtr(handle), deRefStablePtr(value));
                freeStablePtr(handle);
                freeStablePtr(value);
                stgFree(put.cast());
                put = next;
            }
        }
    }
}

#[inline]
unsafe fn should_yield(cap: *mut u8, task: *mut u8, did_gc_last: bool) -> bool {
    unsafe {
        if (!AtomicPtr::from_ptr(&raw mut pending_sync)
            .load(Ordering::Relaxed)
            .is_null()
            && !did_gc_last)
            || AtomicU32::from_ptr(cap.add(CAP_RETURNING).cast()).load(Ordering::Relaxed) != 0
        {
            return true;
        }
        if run_queue_empty(cap) {
            return false;
        }
        let head = read::<*mut u8>(cap, CAP_RUN_HD);
        let bound = read::<*mut u8>(head, TSO_BOUND);
        let incall = read::<*mut u8>(task, TASK_INCALL);
        if read::<*mut u8>(incall, INCALL_TSO).is_null() {
            !bound.is_null()
        } else {
            bound != incall
        }
    }
}

/// Yield the capability while another Task or GC needs it.
///
/// # Safety
///
/// `task` must own `*cap_slot`. The returned slot remains owned by it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_yield(cap_slot: *mut *mut u8, task: *mut u8) {
    unsafe {
        let mut cap = cap_slot.read();
        if !should_yield(cap, task, false)
            && (!run_queue_empty(cap)
                || !inbox_empty(cap)
                || AtomicUsize::from_ptr(&raw mut sched_state).load(Ordering::SeqCst)
                    >= SCHED_INTERRUPTING_VALUE)
        {
            return;
        }
        let mut did_gc_last = false;
        loop {
            if doIdleGCWork(cap.cast(), false) {
                did_gc_last = false;
            } else {
                did_gc_last = yieldCapability(&raw mut cap, task.cast(), !did_gc_last);
            }
            if !should_yield(cap, task, did_gc_last) {
                break;
            }
        }
        cap_slot.write(cap);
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
fn modulo(index: usize, count: usize) -> usize {
    match index.checked_rem(count) {
        Some(value) => value,
        None => unsafe { barf(c"native scheduler push: no capabilities".as_ptr()) },
    }
}

// Note [Native scheduler work sharing]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep free capabilities owned until all selected TSOs have moved. A TSO
// enters a destination run queue before its capability pointer changes.

/// Share queued threads and sparks with free capabilities.
///
/// # Safety
///
/// `task` must own `cap` and each grabbed destination until release.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_push_work(cap: *mut u8, task: *mut u8) {
    unsafe {
        let n_caps = AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut())
            .load(Ordering::Relaxed) as usize;
        if n_caps <= 1 {
            return;
        }
        let n_run = read::<u32>(cap, CAP_N_RUN) as usize;
        let spare = if flags::<bool>(FLAGS_MIGRATE) {
            n_run.saturating_sub(1)
        } else {
            0
        };
        let wanted = spark_count(cap).saturating_add(spare);
        if wanted == 0 {
            return;
        }
        let bytes = n_caps * size_of::<*mut u8>();
        let free_caps = malloc(bytes).cast::<*mut u8>();
        if free_caps.is_null() {
            barf(c"native scheduler push: capability array allocation failed".as_ptr());
        }
        let home = read::<u32>(cap, CAP_NO) as usize;
        let mut i = modulo(home + 1, n_caps);
        let mut n_free = 0;
        while n_free < wanted && i != home {
            let dest = cap_at(i);
            if dest != cap
                && !read::<bool>(dest, CAP_DISABLED)
                && tryGrabCapability(dest.cast(), task.cast())
            {
                if !run_queue_empty(dest)
                    || AtomicU32::from_ptr(dest.add(CAP_RETURNING).cast()).load(Ordering::Relaxed)
                        != 0
                    || !inbox_empty(dest)
                {
                    releaseCapability(dest.cast());
                } else {
                    free_caps.add(n_free).write(dest);
                    n_free += 1;
                }
            }
            i = modulo(i + 1, n_caps);
        }
        if n_free != 0 {
            let mut keep = match (n_run + n_free).checked_div(n_free + 1) {
                Some(value) => value,
                None => barf(c"native scheduler push: invalid free capability count".as_ptr()),
            };
            let mut left = n_run;
            let mut previous = end_queue();
            let mut tso = read::<*mut u8>(cap, CAP_RUN_HD);
            let mut dest_index = 0;
            while tso != end_queue() && left > keep {
                let next = read::<*mut u8>(tso, TSO_LINK);
                write(tso, TSO_LINK, end_queue());
                let bound = read::<*mut u8>(tso, TSO_BOUND);
                let locked = read::<u32>(tso, TSO_FLAGS) & TSO_LOCKED_BIT as u32 != 0;
                if bound == read::<*mut u8>(task, TASK_INCALL) || locked {
                    if previous == end_queue() {
                        write(cap, CAP_RUN_HD, tso);
                    } else {
                        setTSOLink(cap.cast(), previous.cast(), tso.cast());
                    }
                    setTSOPrev(cap.cast(), tso.cast(), previous.cast());
                    previous = tso;
                    keep = keep.saturating_sub(1);
                } else {
                    let dest = free_caps.add(dest_index).read();
                    appendToRunQueue(dest.cast(), tso.cast());
                    if !bound.is_null() {
                        let bound_task = read::<*mut u8>(bound, INCALL_TASK);
                        write(bound_task, TASK_CAP, dest);
                    }
                    store_ptr(tso, TSO_CAP, dest, Ordering::Relaxed);
                    left -= 1;
                    dest_index += 1;
                    if dest_index == n_free {
                        dest_index = 0;
                    }
                }
                tso = next;
            }
            if tso == end_queue() {
                write(cap, CAP_RUN_TL, previous);
            } else {
                setTSOPrev(cap.cast(), tso.cast(), previous.cast());
            }
            if previous == end_queue() {
                write(cap, CAP_RUN_HD, tso);
            } else {
                setTSOLink(cap.cast(), previous.cast(), tso.cast());
            }
            write(cap, CAP_N_RUN, left as u32);
            for idx in 0..n_free {
                let dest = free_caps.add(idx).read();
                write(task, TASK_CAP, dest);
                if spark_count(cap) != 0 {
                    releaseAndWakeupCapability(dest.cast());
                } else {
                    releaseCapability(dest.cast());
                }
            }
        }
        write(task, TASK_CAP, cap);
        free(free_caps.cast());
    }
}

/// Complete transaction validation and allocation-limit handling.
///
/// # Safety
///
/// `cap` must own `tso` after it returned from STG code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_post_run_thread(cap: *mut u8, tso: *mut u8) {
    unsafe {
        let trec = read::<*mut u8>(tso, TSO_TREC);
        if trec != ptr::addr_of!(stg_NO_TREC_closure).cast_mut()
            && AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed)
                == NOT_BLOCKED_VALUE as u32
            && stmValidateNestOfTransactions(cap.cast(), trec.cast(), 1) == 0
        {
            throwToSingleThreaded_(cap.cast(), tso.cast(), ptr::null_mut(), true);
        }
        let limit = read::<i64>(tso, TSO_ALLOC_LIMIT);
        let tso_flags = read::<u32>(tso, TSO_FLAGS);
        if limit < 0 && tso_flags & TSO_ALLOC_LIMIT_BIT as u32 != 0 {
            if allocLimitKill {
                throwToSelf(
                    cap.cast(),
                    tso.cast(),
                    iface_closure(IFACE_ALLOC_EXCEPTION).cast(),
                );
                let grace = flags::<usize>(FLAGS_ALLOC_GRACE).wrapping_mul(BLOCK_BYTES);
                write(tso, TSO_ALLOC_LIMIT, grace as i64);
            } else {
                write(tso, TSO_FLAGS, tso_flags & !(TSO_ALLOC_LIMIT_BIT as u32));
            }
            if allocLimitRunHook {
                let action = rts_apply(
                    cap.cast(),
                    iface_closure(IFACE_ALLOC_HOOK).cast(),
                    tso.cast(),
                );
                let hook = createIOThread(
                    cap.cast(),
                    flags::<u32>(FLAGS_INITIAL_STACK) as usize,
                    action,
                );
                setThreadLabel(
                    cap.cast(),
                    hook,
                    c"allocation limit handler thread".as_ptr().cast_mut(),
                );
                pushOnRunQueue(cap.cast(), hook);
            }
        }
    }
}

/// Delete a TSO selected during scheduler shutdown.
///
/// # Safety
///
/// The current scheduler Task must own `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_delete_thread(tso: *mut c_void) {
    unsafe { deleteThread(tso) }
}
