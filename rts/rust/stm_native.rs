#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("STM_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static stg_NO_TREC_closure: u8;
    static stg_END_STM_CHUNK_LIST_closure: u8;
    static stg_END_STM_WATCH_QUEUE_closure: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_TREC_HEADER_info: u8;
    static stg_TREC_CHUNK_info: u8;
    static stg_TVAR_WATCH_QUEUE_info: u8;
    static mut nonmoving_write_barrier_enabled: usize;
    static n_capabilities: u32;
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn dirty_TVAR(cap: *mut c_void, tvar: *mut u8, old: *mut u8);
    fn updateRemembSetPushClosure(cap: *mut c_void, closure: *mut u8);
    fn tryWakeupThread(cap: *mut c_void, tso: *mut u8);
}

type Ptr = *mut u8;
const TOKEN_BATCH_SIZE: i64 = 1024;
static MAX_COMMITS: AtomicI64 = AtomicI64::new(0);
static TOKEN_LOCKED: AtomicBool = AtomicBool::new(false);

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
unsafe fn write_ptr(base: Ptr, offset: usize, value: Ptr) {
    unsafe { base.add(offset).cast::<Ptr>().write(value) }
}

#[inline]
unsafe fn read_word(base: *const u8, offset: usize) -> usize {
    unsafe { base.add(offset).cast::<usize>().read() }
}

#[inline]
unsafe fn write_word(base: Ptr, offset: usize, value: usize) {
    unsafe { base.add(offset).cast::<usize>().write(value) }
}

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
unsafe fn state(trec: *const u8) -> u32 {
    unsafe { trec.add(TREC_STATE).cast::<u32>().read() }
}

#[inline]
unsafe fn set_state(trec: Ptr, value: usize) {
    unsafe { trec.add(TREC_STATE).cast::<u32>().write(value as u32) }
}

#[inline]
unsafe fn current(tvar: *const u8) -> Ptr {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast_mut().cast()).load(Ordering::Acquire) }
}

#[inline]
unsafe fn set_current(tvar: Ptr, value: Ptr) {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast()).store(value, Ordering::Release) }
}

#[inline]
unsafe fn barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe { AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled) }
            .load(Ordering::Relaxed)
            != 0
}

#[inline]
unsafe fn new_chunk(cap: Ptr) -> Ptr {
    let chunk = unsafe { allocate(cap.cast(), TREC_CHUNK_WORDS) };
    unsafe {
        write_ptr(chunk, 0, (&raw const stg_TREC_CHUNK_info).cast_mut());
        write_ptr(chunk, CHUNK_PREV, end_chunk());
        write_word(chunk, CHUNK_NEXT_INDEX, 0);
    }
    chunk
}

#[inline]
unsafe fn alloc_chunk(cap: Ptr) -> Ptr {
    let chunk = unsafe { read_ptr(cap, CAP_FREE_TREC_CHUNKS) };
    if chunk == end_chunk() {
        unsafe { new_chunk(cap) }
    } else {
        unsafe {
            write_ptr(cap, CAP_FREE_TREC_CHUNKS, read_ptr(chunk, CHUNK_PREV));
            write_ptr(chunk, CHUNK_PREV, end_chunk());
            write_word(chunk, CHUNK_NEXT_INDEX, 0);
        }
        chunk
    }
}

#[inline]
unsafe fn free_chunk(cap: Ptr, chunk: Ptr) {
    unsafe {
        write_ptr(chunk, CHUNK_PREV, read_ptr(cap, CAP_FREE_TREC_CHUNKS));
        write_ptr(cap, CAP_FREE_TREC_CHUNKS, chunk);
    }
}

#[inline]
unsafe fn alloc_header(cap: Ptr, outer: Ptr) -> Ptr {
    let cached = unsafe { read_ptr(cap, CAP_FREE_TREC_HEADERS) };
    let header = if cached == no_trec() {
        let header = unsafe { allocate(cap.cast(), TREC_HEADER_WORDS) };
        unsafe {
            write_ptr(header, 0, (&raw const stg_TREC_HEADER_info).cast_mut());
            write_ptr(header, TREC_CURRENT_CHUNK, new_chunk(cap));
        }
        header
    } else {
        unsafe {
            write_ptr(cap, CAP_FREE_TREC_HEADERS, read_ptr(cached, TREC_OUTER));
            let chunk = read_ptr(cached, TREC_CURRENT_CHUNK);
            write_word(chunk, CHUNK_NEXT_INDEX, 0);
        }
        cached
    };
    unsafe {
        write_ptr(header, TREC_OUTER, outer);
        set_state(
            header,
            if outer == no_trec() {
                TREC_ACTIVE_VALUE
            } else {
                state(outer) as usize
            },
        );
    }
    header
}

#[inline]
unsafe fn free_header(cap: Ptr, trec: Ptr) {
    unsafe {
        let current = read_ptr(trec, TREC_CURRENT_CHUNK);
        let mut chunk = read_ptr(current, CHUNK_PREV);
        while chunk != end_chunk() {
            let prev = read_ptr(chunk, CHUNK_PREV);
            free_chunk(cap, chunk);
            chunk = prev;
        }
        write_ptr(current, CHUNK_PREV, end_chunk());
        write_ptr(trec, TREC_OUTER, read_ptr(cap, CAP_FREE_TREC_HEADERS));
        write_ptr(cap, CAP_FREE_TREC_HEADERS, trec);
    }
}

#[inline]
unsafe fn get_new_entry(cap: Ptr, trec: Ptr) -> Ptr {
    let chunk = unsafe { read_ptr(trec, TREC_CURRENT_CHUNK) };
    let index = unsafe { read_word(chunk, CHUNK_NEXT_INDEX) };
    if index < FULL_CHUNK_ENTRIES {
        unsafe { write_word(chunk, CHUNK_NEXT_INDEX, index + 1) };
        chunk.wrapping_add(CHUNK_ENTRIES + index * ENTRY_SIZE)
    } else {
        let new = unsafe { alloc_chunk(cap) };
        unsafe {
            write_ptr(new, CHUNK_PREV, chunk);
            write_word(new, CHUNK_NEXT_INDEX, 1);
            write_ptr(trec, TREC_CURRENT_CHUNK, new);
        }
        new.wrapping_add(CHUNK_ENTRIES)
    }
}

#[inline]
unsafe fn find_entry(mut trec: Ptr, tvar: Ptr) -> (Ptr, Ptr) {
    unsafe {
        while trec != no_trec() {
            let mut chunk = read_ptr(trec, TREC_CURRENT_CHUNK);
            let mut count = read_word(chunk, CHUNK_NEXT_INDEX);
            while chunk != end_chunk() {
                for index in 0..count {
                    let entry = chunk.add(CHUNK_ENTRIES + index * ENTRY_SIZE);
                    if read_ptr(entry, ENTRY_TVAR) == tvar {
                        return (entry, trec);
                    }
                }
                chunk = read_ptr(chunk, CHUNK_PREV);
                count = FULL_CHUNK_ENTRIES;
            }
            trec = read_ptr(trec, TREC_OUTER);
        }
    }
    (core::ptr::null_mut(), core::ptr::null_mut())
}

#[inline]
unsafe fn read_current(tvar: Ptr) -> Ptr {
    loop {
        let value = unsafe { current(tvar) };
        if !cfg!(ghc_rts_threaded) {
            return value;
        }
        let closure = value.map_addr(|address| address & !7);
        let info = unsafe { read_ptr(closure, 0) };
        if info != (&raw const stg_TREC_HEADER_info).cast_mut() {
            return value;
        }
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn get_token(cap: Ptr) {
    let tokens = unsafe { cap.add(CAP_TRANSACTION_TOKENS).cast::<u32>() };
    if unsafe { tokens.read() } == 0 {
        while TOKEN_LOCKED
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        MAX_COMMITS.fetch_add(TOKEN_BATCH_SIZE, Ordering::Relaxed);
        unsafe { tokens.write(TOKEN_BATCH_SIZE as u32) };
        TOKEN_LOCKED.store(false, Ordering::Release);
    }
    unsafe { tokens.write(tokens.read() - 1) };
}

// Note [Native STM records]
// ~~~~~~~~~~~~~~~~~~~~~~~~~
// A transaction owns its current chunk and can reuse a header or old chunk
// from its capability. A read in a child transaction copies the parent entry
// into the child. Writes keep the original expected value for validation.

/// Start one STM transaction and return its record.
///
/// # Safety
///
/// The caller must own `cap` and pass a valid enclosing record or NO_TREC.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmStartTransaction(cap: Ptr, outer: Ptr) -> Ptr {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        get_token(cap)
    };
    unsafe { alloc_header(cap, outer) }
}

/// Read a TVar in the specified transaction.
///
/// # Safety
///
/// The caller must own `cap` and keep `trec` and `tvar` live across the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmReadTVar(cap: Ptr, trec: Ptr, tvar: Ptr) -> Ptr {
    let (entry, owner) = unsafe { find_entry(trec, tvar) };
    if !entry.is_null() && owner == trec {
        return unsafe { read_ptr(entry, ENTRY_NEW) };
    }
    let (expected, value) = if entry.is_null() {
        let value = unsafe { read_current(tvar) };
        (value, value)
    } else {
        unsafe { (read_ptr(entry, ENTRY_EXPECTED), read_ptr(entry, ENTRY_NEW)) }
    };
    let new = unsafe { get_new_entry(cap, trec) };
    unsafe {
        write_ptr(new, ENTRY_TVAR, tvar);
        write_ptr(new, ENTRY_EXPECTED, expected);
        write_ptr(new, ENTRY_NEW, value);
    }
    value
}

/// Write a TVar in the specified transaction.
///
/// # Safety
///
/// The caller must own `cap` and keep all pointers live across the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmWriteTVar(cap: Ptr, trec: Ptr, tvar: Ptr, value: Ptr) {
    let (entry, owner) = unsafe { find_entry(trec, tvar) };
    if !entry.is_null() && owner == trec {
        if unsafe { barrier_enabled() } {
            unsafe { updateRemembSetPushClosure(cap.cast(), read_ptr(entry, ENTRY_NEW)) };
        }
        unsafe { write_ptr(entry, ENTRY_NEW, value) };
        return;
    }
    let expected = if entry.is_null() {
        unsafe { read_current(tvar) }
    } else {
        unsafe { read_ptr(entry, ENTRY_EXPECTED) }
    };
    let new = unsafe { get_new_entry(cap, trec) };
    unsafe {
        write_ptr(new, ENTRY_TVAR, tvar);
        write_ptr(new, ENTRY_EXPECTED, expected);
        write_ptr(new, ENTRY_NEW, value);
    }
}

#[inline]
unsafe fn for_each_entry(trec: Ptr, mut visit: impl FnMut(Ptr) -> bool) {
    unsafe {
        let mut chunk = read_ptr(trec, TREC_CURRENT_CHUNK);
        let mut count = read_word(chunk, CHUNK_NEXT_INDEX);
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
unsafe fn entry_is_update(entry: Ptr) -> bool {
    unsafe { read_ptr(entry, ENTRY_EXPECTED) != read_ptr(entry, ENTRY_NEW) }
}

#[inline]
unsafe fn tvar_slot(tvar: Ptr) -> &'static AtomicPtr<u8> {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_CURRENT).cast()) }
}

#[inline]
unsafe fn lock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr) -> Ptr {
    if !cfg!(ghc_rts_threaded) {
        return unsafe { current(tvar) };
    }
    loop {
        let value = unsafe { read_current(tvar) };
        let exchanged = unsafe { tvar_slot(tvar) }.compare_exchange(
            value,
            trec,
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if exchanged.is_ok() {
            if !value.is_null() && unsafe { barrier_enabled() } {
                unsafe { updateRemembSetPushClosure(cap.cast(), value) };
            }
            return value;
        }
    }
}

#[inline]
unsafe fn cond_lock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr, expected: Ptr) -> bool {
    if !cfg!(ghc_rts_threaded) {
        return unsafe { current(tvar) == expected };
    }
    let result = unsafe { tvar_slot(tvar) }.compare_exchange(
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
unsafe fn unlock_tvar(cap: Ptr, trec: Ptr, tvar: Ptr, value: Ptr, force: bool) {
    if cfg!(ghc_rts_threaded) {
        unsafe {
            set_current(tvar, value);
            dirty_TVAR(cap.cast(), tvar, trec);
        }
    } else if force {
        let old = unsafe { current(tvar) };
        unsafe {
            set_current(tvar, value);
            dirty_TVAR(cap.cast(), tvar, old);
        }
    }
}

#[inline]
unsafe fn revert_ownership(cap: Ptr, trec: Ptr, all: bool) {
    if !cfg!(ghc_rts_threaded) {
        return;
    }
    unsafe {
        for_each_entry(trec, |entry| {
            if all || entry_is_update(entry) {
                let tvar = read_ptr(entry, ENTRY_TVAR);
                if current(tvar) == trec {
                    unlock_tvar(cap, trec, tvar, read_ptr(entry, ENTRY_EXPECTED), true);
                }
            }
            true
        });
    }
}

#[inline]
unsafe fn validate_and_acquire(cap: Ptr, trec: Ptr, all: bool, retain: bool) -> bool {
    let mut valid = unsafe { state(trec) as usize != TREC_CONDEMNED_VALUE };
    if valid {
        unsafe {
            for_each_entry(trec, |entry| {
                let tvar = read_ptr(entry, ENTRY_TVAR);
                let expected = read_ptr(entry, ENTRY_EXPECTED);
                if all || entry_is_update(entry) {
                    valid = cond_lock_tvar(cap, trec, tvar, expected);
                } else if cfg!(ghc_rts_threaded) {
                    if current(tvar) != expected {
                        valid = false;
                    } else {
                        let version = AtomicI64::from_ptr(tvar.add(TVAR_NUM_UPDATES).cast())
                            .load(Ordering::SeqCst);
                        entry.add(ENTRY_NUM_UPDATES).cast::<i64>().write(version);
                        valid = current(tvar) == expected;
                    }
                }
                valid
            });
        }
    }
    if !valid || !retain {
        unsafe { revert_ownership(cap, trec, all) };
    }
    valid
}

#[inline]
unsafe fn check_read_only(trec: Ptr) -> bool {
    if !cfg!(ghc_rts_threaded) {
        return true;
    }
    let mut valid = true;
    unsafe {
        for_each_entry(trec, |entry| {
            if !entry_is_update(entry) {
                let tvar = read_ptr(entry, ENTRY_TVAR);
                let value = current(tvar);
                let version =
                    AtomicI64::from_ptr(tvar.add(TVAR_NUM_UPDATES).cast()).load(Ordering::SeqCst);
                valid = value == read_ptr(entry, ENTRY_EXPECTED)
                    && version == entry.add(ENTRY_NUM_UPDATES).cast::<i64>().read();
            }
            valid
        });
    }
    valid
}

#[inline]
unsafe fn alloc_watch(cap: Ptr, closure: Ptr) -> Ptr {
    let cached = unsafe { read_ptr(cap, CAP_FREE_WATCH_QUEUES) };
    if cached == end_watch() {
        let watcher = unsafe { allocate(cap.cast(), WATCH_QUEUE_WORDS) };
        unsafe {
            write_ptr(
                watcher,
                0,
                (&raw const stg_TVAR_WATCH_QUEUE_info).cast_mut(),
            );
            write_ptr(watcher, WATCH_CLOSURE, closure);
        }
        watcher
    } else {
        unsafe {
            write_ptr(cap, CAP_FREE_WATCH_QUEUES, read_ptr(cached, WATCH_NEXT));
            write_ptr(cached, WATCH_CLOSURE, closure);
        }
        cached
    }
}

#[inline]
unsafe fn free_watch(cap: Ptr, watcher: Ptr) {
    unsafe {
        write_ptr(watcher, WATCH_NEXT, read_ptr(cap, CAP_FREE_WATCH_QUEUES));
        write_ptr(cap, CAP_FREE_WATCH_QUEUES, watcher);
    }
}

#[inline]
unsafe fn watch_head(tvar: Ptr) -> Ptr {
    unsafe { AtomicPtr::from_ptr(tvar.add(TVAR_FIRST_WATCH).cast()).load(Ordering::Acquire) }
}

#[inline]
unsafe fn set_watch_head(tvar: Ptr, watcher: Ptr) {
    unsafe {
        AtomicPtr::from_ptr(tvar.add(TVAR_FIRST_WATCH).cast()).store(watcher, Ordering::Release)
    }
}

#[inline]
unsafe fn build_watch_queues(cap: Ptr, tso: Ptr, trec: Ptr) {
    unsafe {
        for_each_entry(trec, |entry| {
            let tvar = read_ptr(entry, ENTRY_TVAR);
            let old = watch_head(tvar);
            let watcher = alloc_watch(cap, tso);
            write_ptr(watcher, WATCH_NEXT, old);
            write_ptr(watcher, WATCH_PREV, end_watch());
            if old != end_watch() {
                write_ptr(old, WATCH_PREV, watcher);
            }
            set_watch_head(tvar, watcher);
            write_ptr(entry, ENTRY_NEW, watcher);
            dirty_TVAR(cap.cast(), tvar, old);
            true
        });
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
            unlock_tvar(cap, trec, tvar, saw, false);
            true
        });
    }
}

#[inline]
unsafe fn unpark_waiters(cap: Ptr, tvar: Ptr) {
    unsafe {
        let mut watcher = watch_head(tvar);
        let mut last = watcher;
        while watcher != end_watch() {
            last = watcher;
            watcher = read_ptr(watcher, WATCH_NEXT);
        }
        watcher = last;
        while watcher != end_watch() {
            tryWakeupThread(cap.cast(), read_ptr(watcher, WATCH_CLOSURE));
            watcher = read_ptr(watcher, WATCH_PREV);
        }
    }
}

#[inline]
unsafe fn park_tso(tso: Ptr) {
    unsafe {
        write_ptr(
            tso,
            TSO_BLOCK_INFO_UNUSED,
            (&raw const stg_END_TSO_QUEUE_closure).cast_mut(),
        );
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
            .store(BLOCKED_ON_STM_VALUE as u32, Ordering::Release);
    }
}

#[inline]
unsafe fn merge_update(cap: Ptr, parent: Ptr, tvar: Ptr, expected: Ptr, value: Ptr) {
    let (entry, owner) = unsafe { find_entry(parent, tvar) };
    if !entry.is_null() && owner == parent {
        unsafe {
            if read_ptr(entry, ENTRY_EXPECTED) != expected {
                set_state(parent, TREC_CONDEMNED_VALUE);
            }
            write_ptr(entry, ENTRY_NEW, value);
        }
    } else {
        let new = unsafe { get_new_entry(cap, parent) };
        unsafe {
            write_ptr(new, ENTRY_TVAR, tvar);
            write_ptr(new, ENTRY_EXPECTED, expected);
            write_ptr(new, ENTRY_NEW, value);
        }
    }
}

#[inline]
unsafe fn merge_read(cap: Ptr, parent: Ptr, tvar: Ptr, expected: Ptr) {
    let (entry, owner) = unsafe { find_entry(parent, tvar) };
    if !entry.is_null() {
        unsafe {
            if read_ptr(entry, ENTRY_EXPECTED) != expected {
                set_state(owner, TREC_CONDEMNED_VALUE);
            }
        }
    } else {
        let new = unsafe { get_new_entry(cap, parent) };
        unsafe {
            write_ptr(new, ENTRY_TVAR, tvar);
            write_ptr(new, ENTRY_EXPECTED, expected);
            write_ptr(new, ENTRY_NEW, expected);
        }
    }
}

// Note [Native STM commit ordering]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The threaded RTS locks each updated TVar before it checks read-only
// versions. It wakes waiters and increments the version before it releases
// each lock. A failed validation releases every lock the record still owns.

/// Commit a top-level STM transaction.
///
/// # Safety
///
/// The caller must own `cap` and pass an active top-level record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmCommitTransaction(cap: Ptr, trec: Ptr) -> usize {
    let max_start = MAX_COMMITS.load(Ordering::Relaxed);
    let mut valid = unsafe { validate_and_acquire(cap, trec, !cfg!(ghc_rts_threaded), true) };
    if valid {
        if cfg!(ghc_rts_threaded) {
            valid = unsafe { check_read_only(trec) };
            let max_end = MAX_COMMITS.load(Ordering::Relaxed);
            let capabilities = unsafe {
                AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
            };
            let concurrent = max_end
                .wrapping_sub(max_start)
                .wrapping_add((capabilities as i64).wrapping_mul(TOKEN_BATCH_SIZE));
            if concurrent >> 32 > 0 {
                valid = false;
            }
        }
        if valid {
            unsafe {
                for_each_entry(trec, |entry| {
                    let tvar = read_ptr(entry, ENTRY_TVAR);
                    if !cfg!(ghc_rts_threaded) || entry_is_update(entry) {
                        unpark_waiters(cap, tvar);
                        if cfg!(ghc_rts_threaded) {
                            let slot = tvar.add(TVAR_NUM_UPDATES).cast::<i64>();
                            slot.write(slot.read().wrapping_add(1));
                        }
                        unlock_tvar(cap, trec, tvar, read_ptr(entry, ENTRY_NEW), true);
                    }
                    true
                });
            }
        } else {
            unsafe { revert_ownership(cap, trec, false) };
        }
    }
    unsafe { free_header(cap, trec) };
    valid as usize
}

/// Commit a nested transaction into its parent record.
///
/// # Safety
///
/// The caller must own `cap` and pass an active nested record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmCommitNestedTransaction(cap: Ptr, trec: Ptr) -> usize {
    let parent = unsafe { read_ptr(trec, TREC_OUTER) };
    let mut valid = unsafe { validate_and_acquire(cap, trec, !cfg!(ghc_rts_threaded), true) };
    if valid {
        if cfg!(ghc_rts_threaded) {
            valid = unsafe { check_read_only(trec) };
        }
        if valid {
            unsafe {
                for_each_entry(trec, |entry| {
                    let tvar = read_ptr(entry, ENTRY_TVAR);
                    let expected = read_ptr(entry, ENTRY_EXPECTED);
                    let value = read_ptr(entry, ENTRY_NEW);
                    if entry_is_update(entry) {
                        unlock_tvar(cap, trec, tvar, expected, false);
                    }
                    merge_update(cap, parent, tvar, expected, value);
                    true
                });
            }
        } else {
            unsafe { revert_ownership(cap, trec, false) };
        }
    }
    unsafe { free_header(cap, trec) };
    valid as usize
}

/// Abort one transaction and retain nested reads in its parent.
///
/// # Safety
///
/// The caller must own `cap` and pass a live transaction record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmAbortTransaction(cap: Ptr, trec: Ptr) {
    let outer = unsafe { read_ptr(trec, TREC_OUTER) };
    if outer == no_trec() {
        if unsafe { state(trec) as usize == TREC_WAITING_VALUE } {
            unsafe { remove_watch_queues(cap, trec) };
        }
    } else {
        unsafe {
            for_each_entry(trec, |entry| {
                merge_read(
                    cap,
                    outer,
                    read_ptr(entry, ENTRY_TVAR),
                    read_ptr(entry, ENTRY_EXPECTED),
                );
                true
            });
        }
    }
    unsafe { set_state(trec, TREC_ABORTED_VALUE) };
}

/// Return an aborted or condemned transaction record to the capability.
///
/// # Safety
///
/// The caller must own `cap` and pass an aborted or condemned record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmFreeAbortedTRec(cap: Ptr, trec: Ptr) {
    unsafe { free_header(cap, trec) };
}

/// Put a valid transaction on its TVars' watch queues.
///
/// # Safety
///
/// The caller must own `cap` and pass its current TSO and top-level record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmWait(cap: Ptr, tso: Ptr, trec: Ptr) -> usize {
    let valid = unsafe { validate_and_acquire(cap, trec, true, true) };
    if valid {
        unsafe {
            build_watch_queues(cap, tso, trec);
            park_tso(tso);
            set_state(trec, TREC_WAITING_VALUE);
        }
    } else {
        unsafe { free_header(cap, trec) };
    }
    valid as usize
}

/// Release a waiting transaction's TVar locks after the TSO is safe to wake.
///
/// # Safety
///
/// The caller must own `cap` and pass a waiting record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmWaitUnlock(cap: Ptr, trec: Ptr) {
    unsafe { revert_ownership(cap, trec, true) };
}

/// Check a waiting transaction and either park it again or remove its queues.
///
/// # Safety
///
/// The caller must own `cap` and pass its current TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmReWait(cap: Ptr, tso: Ptr) -> usize {
    let trec = unsafe { read_ptr(tso, TSO_TREC) };
    let valid = unsafe { validate_and_acquire(cap, trec, true, true) };
    if valid {
        unsafe {
            park_tso(tso);
            revert_ownership(cap, trec, true);
        }
    } else {
        if unsafe { state(trec) as usize != TREC_CONDEMNED_VALUE } {
            unsafe { remove_watch_queues(cap, trec) };
        }
        unsafe { free_header(cap, trec) };
    }
    valid as usize
}
