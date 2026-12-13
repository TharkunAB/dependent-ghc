#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("STM_LIFECYCLE_LAYOUT_RS"));

unsafe extern "C" {
    static stg_NO_TREC_closure: u8;
    static stg_END_STM_CHUNK_LIST_closure: u8;
    static stg_END_STM_WATCH_QUEUE_closure: u8;
    static stg_TREC_HEADER_info: u8;
    static mut nonmoving_write_barrier_enabled: usize;
    fn dirty_TVAR(cap: *mut c_void, tvar: *mut u8, old: *mut u8);
    fn updateRemembSetPushClosure(cap: *mut c_void, closure: *mut u8);
}

type Ptr = *mut u8;

#[inline]
fn no_trec() -> Ptr {
    (&raw const stg_NO_TREC_closure).cast_mut()
}

#[inline]
fn end_chunk() -> Ptr {
    (&raw const stg_END_STM_CHUNK_LIST_closure).cast_mut()
}

#[inline]
fn end_watch() -> Ptr {
    (&raw const stg_END_STM_WATCH_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
unsafe fn write_ptr(base: Ptr, offset: usize, value: Ptr) {
    unsafe { base.add(offset).cast::<Ptr>().write(value) }
}

#[inline]
unsafe fn state(trec: *const u8) -> usize {
    unsafe { trec.add(TREC_STATE).cast::<u32>().read() as usize }
}

#[inline]
unsafe fn set_state(trec: Ptr, value: usize) {
    unsafe { trec.add(TREC_STATE).cast::<u32>().write(value as u32) }
}

#[inline]
unsafe fn current(tvar: *const u8, order: Ordering) -> Ptr {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast_mut().cast()).load(order) }
}

#[inline]
unsafe fn info_ptr(closure: *const u8) -> Ptr {
    unsafe { AtomicPtr::from_ptr(closure.cast_mut().cast()).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn set_current(tvar: Ptr, value: Ptr) {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast()).store(value, Ordering::Release) }
}

#[inline]
unsafe fn set_watch_head(tvar: Ptr, watcher: Ptr) {
    unsafe {
        AtomicPtr::from_ptr(tvar.add(TVAR_FIRST_WATCH).cast()).store(watcher, Ordering::Release)
    }
}

#[inline]
unsafe fn barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe { AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled) }
            .load(Ordering::Relaxed)
            != 0
}

#[inline]
unsafe fn for_each_entry(trec: Ptr, mut visit: impl FnMut(Ptr) -> bool) {
    unsafe {
        let mut chunk = read_ptr(trec, TREC_CURRENT_CHUNK);
        let mut count = chunk.add(CHUNK_NEXT_INDEX).cast::<usize>().read();
        while chunk != end_chunk() {
            for index in 0..count {
                if !visit(chunk.add(CHUNK_ENTRIES + index * ENTRY_SIZE)) {
                    return;
                }
            }
            chunk = read_ptr(chunk, CHUNK_PREV);
            count = FULL_CHUNK_ENTRIES;
        }
    }
}

#[inline]
unsafe fn cond_lock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr, expected: Ptr) -> bool {
    if !cfg!(ghc_rts_threaded) {
        return unsafe { current(tvar, Ordering::Acquire) == expected };
    }
    let result = unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast()) }.compare_exchange(
        expected,
        trec,
        Ordering::SeqCst,
        Ordering::SeqCst,
    );
    let old = match result {
        Ok(_) => expected,
        Err(actual) => actual,
    };
    if !old.is_null() && unsafe { barrier_enabled() } {
        unsafe { updateRemembSetPushClosure(cap.cast(), expected) };
    }
    result.is_ok()
}

#[inline]
unsafe fn lock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr) -> Ptr {
    if !cfg!(ghc_rts_threaded) {
        return unsafe { current(tvar, Ordering::Acquire) };
    }
    loop {
        let old = unsafe { current(tvar, Ordering::Acquire) };
        let closure = old.map_addr(|address| address & !7);
        let info = unsafe { info_ptr(closure) };
        if info == (&raw const stg_TREC_HEADER_info).cast_mut() {
            continue;
        }
        if unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast()) }
            .compare_exchange(old, trec, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            if !old.is_null() && unsafe { barrier_enabled() } {
                unsafe { updateRemembSetPushClosure(cap.cast(), old) };
            }
            return old;
        }
    }
}

#[inline]
unsafe fn unlock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr, value: Ptr) {
    if cfg!(ghc_rts_threaded) {
        unsafe {
            set_current(tvar, value);
            dirty_TVAR(cap.cast(), tvar, trec);
        }
    }
}

#[inline]
unsafe fn revert_all(cap: Ptr, trec: Ptr) {
    if !cfg!(ghc_rts_threaded) {
        return;
    }
    unsafe {
        for_each_entry(trec, |entry| {
            let tvar = read_ptr(entry, ENTRY_TVAR);
            if current(tvar, Ordering::Acquire) == trec {
                unlock_tvar(cap, trec, tvar, read_ptr(entry, ENTRY_EXPECTED));
            }
            true
        });
    }
}

#[inline]
unsafe fn validate_pessimistic(cap: Ptr, trec: Ptr) -> bool {
    let mut valid = unsafe { state(trec) != TREC_CONDEMNED_VALUE };
    if valid {
        unsafe {
            for_each_entry(trec, |entry| {
                let tvar = read_ptr(entry, ENTRY_TVAR);
                valid = cond_lock_tvar(cap, trec, tvar, read_ptr(entry, ENTRY_EXPECTED));
                valid
            });
        }
    }
    unsafe { revert_all(cap, trec) };
    valid
}

#[inline]
unsafe fn free_watch(cap: Ptr, watcher: Ptr) {
    unsafe {
        write_ptr(watcher, WATCH_NEXT, read_ptr(cap, CAP_FREE_WATCH_QUEUES));
        write_ptr(cap, CAP_FREE_WATCH_QUEUES, watcher);
    }
}

#[inline]
unsafe fn remove_watch_queues(cap: Ptr, trec: Ptr) {
    unsafe {
        for_each_entry(trec, |entry| {
            let tvar = read_ptr(entry, ENTRY_TVAR);
            let saw = lock_tvar(cap, trec, tvar);
            let watcher = read_ptr(entry, ENTRY_NEW);
            let next = read_ptr(watcher, WATCH_NEXT);
            let prev = read_ptr(watcher, WATCH_PREV);
            if next != end_watch() {
                write_ptr(next, WATCH_PREV, prev);
            }
            if prev != end_watch() {
                write_ptr(prev, WATCH_NEXT, next);
            } else {
                set_watch_head(tvar, next);
                dirty_TVAR(cap.cast(), tvar, watcher);
            }
            free_watch(cap, watcher);
            unlock_tvar(cap, trec, tvar, saw);
            true
        });
    }
}

// Note [Native STM lifecycle checks]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The optimistic check accepts a TVar held by a transaction. The pessimistic
// check locks every TVar and releases every lock before it returns. A waiting
// transaction removes its watch entries before it becomes condemned.

/// Clear the capability's STM reuse lists before garbage collection.
///
/// # Safety
///
/// The caller must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmPreGCHook(cap: Ptr) {
    unsafe {
        write_ptr(cap, CAP_FREE_WATCH_QUEUES, end_watch());
        write_ptr(cap, CAP_FREE_TREC_CHUNKS, end_chunk());
        write_ptr(cap, CAP_FREE_TREC_HEADERS, no_trec());
    }
}

/// Mark a transaction invalid and remove its watch entries if it waits.
///
/// # Safety
///
/// The caller must own `cap` and pass a live transaction record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmCondemnTransaction(cap: Ptr, trec: Ptr) {
    if unsafe { state(trec) == TREC_WAITING_VALUE } {
        unsafe { remove_watch_queues(cap, trec) };
    }
    unsafe { set_state(trec, TREC_CONDEMNED_VALUE) };
}

/// Check a transaction without locking its TVars.
///
/// # Safety
///
/// The caller must keep `trec` and its TVars live during the check.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn validate_trec_optimistic(_cap: Ptr, trec: Ptr) -> c_int {
    if unsafe { state(trec) == TREC_CONDEMNED_VALUE } {
        return 0;
    }
    let mut valid = true;
    unsafe {
        for_each_entry(trec, |entry| {
            let tvar = read_ptr(entry, ENTRY_TVAR);
            let observed = current(tvar, Ordering::Relaxed);
            if observed != read_ptr(entry, ENTRY_EXPECTED) {
                let closure = observed.map_addr(|address| address & !7);
                let info = info_ptr(closure);
                valid = info == (&raw const stg_TREC_HEADER_info).cast_mut();
            }
            valid
        });
    }
    valid as c_int
}

/// Validate a transaction and every enclosing transaction.
///
/// # Safety
///
/// The caller must own `cap` and keep the transaction chain live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmValidateNestOfTransactions(
    cap: Ptr,
    trec: Ptr,
    optimistically: c_int,
) -> c_int {
    let mut current_trec = trec;
    let mut valid = true;
    while current_trec != no_trec() {
        let one = if optimistically != 0 {
            unsafe { validate_trec_optimistic(cap, current_trec) != 0 }
        } else {
            unsafe { validate_pessimistic(cap, current_trec) }
        };
        valid &= one;
        current_trec = unsafe { read_ptr(current_trec, TREC_OUTER) };
    }
    if !valid && unsafe { state(trec) != TREC_WAITING_VALUE } {
        unsafe { set_state(trec, TREC_CONDEMNED_VALUE) };
    }
    valid as c_int
}
