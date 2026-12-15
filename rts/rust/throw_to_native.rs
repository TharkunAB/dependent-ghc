#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
use core::hint::spin_loop;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU16, AtomicU32, AtomicUsize, Ordering, fence};

include!(env!("THROW_TO_LAYOUT_RS"));

type Ptr = *mut u8;

unsafe extern "C" {
    static n_capabilities: u32;
    static nonmoving_write_barrier_enabled: usize;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_MSG_NULL_info: u8;
    static stg_MSG_THROWTO_info: u8;
    static stg_MVAR_CLEAN_info: u8;
    static stg_MVAR_DIRTY_info: u8;
    static stg_IND_info: u8;
    fn yieldThread();
    fn dirty_TSO(cap: *mut c_void, tso: *mut c_void);
    fn tryWakeupThread(cap: *mut c_void, tso: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn syncIOCancel(iomgr: *mut c_void, tso: *mut c_void);
    fn syncDelayCancel(iomgr: *mut c_void, tso: *mut c_void);
    fn updateRemembSetPushClosure(cap: *mut c_void, closure: *mut c_void);
    fn raiseAsync(
        cap: *mut c_void,
        tso: *mut c_void,
        exception: *mut c_void,
        stop_at_atomically: bool,
        stop_here: *mut c_void,
    ) -> *mut c_void;
    fn throwTo(
        cap: *mut c_void,
        source: *mut c_void,
        target: *mut c_void,
        exception: *mut c_void,
    ) -> *mut u8;
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_threaded)]
    fn sendMessage(from: *mut c_void, to: *mut c_void, message: *mut c_void);
    #[cfg(ghc_rts_threaded)]
    fn interruptWorkerTask(task: *mut c_void);
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosure(closure: *mut c_void);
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
unsafe fn pointer_slot(base: Ptr, offset: usize) -> &'static AtomicPtr<u8> {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()) }
}

#[inline]
unsafe fn load_ptr(base: Ptr, offset: usize, order: Ordering) -> Ptr {
    unsafe { pointer_slot(base, offset).load(order) }
}

#[inline]
unsafe fn store_ptr(base: Ptr, offset: usize, value: Ptr, order: Ordering) {
    unsafe { pointer_slot(base, offset).store(value, order) }
}

#[inline]
fn end_queue() -> Ptr {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
fn info(symbol: *const u8) -> Ptr {
    symbol.cast_mut()
}

#[inline]
unsafe fn flags(tso: Ptr) -> usize {
    unsafe { AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()).load(Ordering::Relaxed) as usize }
}

#[inline]
unsafe fn mask_blocks(tso: Ptr) -> bool {
    unsafe { flags(tso) & (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) == TSO_BLOCKEX_VALUE }
}

#[inline]
unsafe fn barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe {
            AtomicUsize::from_ptr((&raw const nonmoving_write_barrier_enabled).cast_mut())
                .load(Ordering::Relaxed)
                != 0
        }
}

#[inline]
unsafe fn lock_closure(closure: Ptr) -> Ptr {
    let slot = unsafe { pointer_slot(closure, MSG_INFO) };
    if !cfg!(ghc_rts_threaded)
        || unsafe {
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
        } == 1
    {
        return slot.load(Ordering::Relaxed);
    }
    let whitehole = &raw const stg_WHITEHOLE_info;
    loop {
        for _ in 0..SPIN_COUNT_VALUE {
            let previous = slot.swap(info(whitehole), Ordering::SeqCst);
            if previous != info(whitehole) {
                return previous;
            }
            spin_loop();
        }
        unsafe { yieldThread() };
    }
}

#[inline]
unsafe fn try_lock_closure(closure: Ptr) -> Option<Ptr> {
    let slot = unsafe { pointer_slot(closure, MSG_INFO) };
    if !cfg!(ghc_rts_threaded)
        || unsafe {
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
        } == 1
    {
        return Some(slot.load(Ordering::Relaxed));
    }
    let whitehole = info(&raw const stg_WHITEHOLE_info);
    let previous = slot.swap(whitehole, Ordering::SeqCst);
    (previous != whitehole).then_some(previous)
}

#[inline]
unsafe fn unlock_closure(closure: Ptr, previous: Ptr) {
    unsafe { store_ptr(closure, MSG_INFO, previous, Ordering::Release) };
}

#[inline]
unsafe fn overwrite_info(closure: Ptr, replacement: Ptr) {
    unsafe {
        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(closure.cast());
        store_ptr(closure, MSG_INFO, replacement, Ordering::Relaxed);
    }
}

/// Record each old message field before the collector sees a new info pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushMessageThrowTo(cap: *mut c_void, message: *mut u8) {
    unsafe {
        for offset in [MSG_LINK, MSG_SOURCE, MSG_TARGET, MSG_EXCEPTION] {
            updateRemembSetPushClosure(cap, read_ptr(message, offset).cast());
        }
    }
}

#[inline]
unsafe fn done_with_message(cap: *mut c_void, message: Ptr) {
    unsafe {
        if barrier_enabled() {
            updateRemembSetPushMessageThrowTo(cap, message);
        }
        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(message.cast());
        // The new info pointer publishes completion to other capabilities.
        store_ptr(
            message,
            MSG_INFO,
            info(&raw const stg_MSG_NULL_info),
            Ordering::Release,
        );
    }
}

#[inline]
unsafe fn blocked_throw_to(cap: *mut c_void, target: Ptr, message: Ptr) {
    unsafe {
        dirty_TSO(cap, target.cast());
        write_ptr(message, MSG_LINK, read_ptr(target, TSO_BLOCKED_EXCEPTIONS));
        write_ptr(target, TSO_BLOCKED_EXCEPTIONS, message);
    }
}

#[inline]
unsafe fn raise(cap: *mut c_void, target: Ptr, message: Ptr) {
    unsafe {
        raiseAsync(
            cap,
            target.cast(),
            read_ptr(message, MSG_EXCEPTION).cast(),
            false,
            ptr::null_mut(),
        );
    }
}

#[inline]
unsafe fn remove_from_mvar_blocked_queue(tso: Ptr) {
    unsafe {
        let mvar = read_ptr(tso, TSO_BLOCK_INFO);
        let queue = read_ptr(tso, TSO_LINK);
        if queue == end_queue() {
            return;
        }
        if read_ptr(mvar, MVAR_HEAD) == queue {
            write_ptr(mvar, MVAR_HEAD, read_ptr(queue, QUEUE_LINK));
            overwrite_info(queue, info(&raw const stg_IND_info));
            if read_ptr(mvar, MVAR_TAIL) == queue {
                write_ptr(mvar, MVAR_TAIL, end_queue());
            }
        } else if read_ptr(mvar, MVAR_TAIL) == queue {
            overwrite_info(queue, info(&raw const stg_MSG_NULL_info));
        } else {
            overwrite_info(queue, info(&raw const stg_IND_info));
        }
        write_ptr(tso, TSO_LINK, end_queue());
    }
}

#[inline]
unsafe fn unblock_and_append(cap: *mut c_void, tso: Ptr) {
    unsafe {
        let reason = AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire)
            as usize
            & WHY_MASK;
        match reason {
            NOT_BLOCKED_VALUE | THREAD_MIGRATING_VALUE => return,
            BLOCKED_ON_STM_VALUE | BLOCKED_ON_BLACKHOLE_VALUE => {}
            BLOCKED_ON_MVAR_VALUE | BLOCKED_ON_MVAR_READ_VALUE => {
                remove_from_mvar_blocked_queue(tso)
            }
            BLOCKED_ON_MSG_THROWTO_VALUE => done_with_message(cap, read_ptr(tso, TSO_BLOCK_INFO)),
            BLOCKED_ON_READ_VALUE | BLOCKED_ON_WRITE_VALUE | BLOCKED_ON_DO_PROC_VALUE => {
                syncIOCancel(read_ptr(cap.cast(), CAP_IOMGR).cast(), tso.cast());
                return;
            }
            BLOCKED_ON_DELAY_VALUE => {
                syncDelayCancel(read_ptr(cap.cast(), CAP_IOMGR).cast(), tso.cast());
                return;
            }
            _ => barf(c"unblockAndAppendToRunQueue: %d".as_ptr(), reason as i32),
        }
        appendToRunQueue(cap, tso.cast());
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
            .store(NOT_BLOCKED_VALUE as u32, Ordering::Release);
    }
}

// Note [ThrowTo ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~
// The target capability owns a blocked-exception queue. A sender owns its
// new message lock until it records its blocked state. The target capability
// locks an existing blocking object before it revokes that operation.

/// Route a locked throwTo message to the target or defer delivery.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn throwToMsg(cap: *mut c_void, message: Ptr) -> u32 {
    unsafe {
        let target = load_ptr(message, MSG_TARGET, Ordering::Acquire);
        loop {
            let what_next = AtomicU16::from_ptr(target.add(TSO_WHAT_NEXT).cast())
                .load(Ordering::SeqCst) as usize;
            if what_next == THREAD_COMPLETE_VALUE || what_next == THREAD_KILLED_VALUE {
                return THROWTO_SUCCESS_VALUE as u32;
            }
            let owner = read_ptr(target, TSO_CAP);
            if owner != cap.cast() {
                #[cfg(ghc_rts_threaded)]
                sendMessage(cap, owner.cast(), message.cast());
                return THROWTO_BLOCKED_VALUE as u32;
            }
            let reason = AtomicU32::from_ptr(target.add(TSO_WHY_BLOCKED).cast())
                .load(Ordering::Acquire) as usize
                & WHY_MASK;
            match reason {
                NOT_BLOCKED_VALUE => {
                    if flags(target) & TSO_BLOCKEX_VALUE == 0 {
                        raise(cap, target, message);
                        return THROWTO_SUCCESS_VALUE as u32;
                    }
                    blocked_throw_to(cap, target, message);
                    return THROWTO_BLOCKED_VALUE as u32;
                }
                BLOCKED_ON_MSG_THROWTO_VALUE => {
                    let old_message = read_ptr(target, TSO_BLOCK_INFO);
                    let previous = if old_message.addr() < message.addr() {
                        Some(lock_closure(old_message))
                    } else {
                        try_lock_closure(old_message)
                    };
                    let Some(previous) = previous else {
                        #[cfg(ghc_rts_threaded)]
                        sendMessage(cap, read_ptr(target, TSO_CAP).cast(), message.cast());
                        return THROWTO_BLOCKED_VALUE as u32;
                    };
                    if previous == info(&raw const stg_MSG_NULL_info) {
                        unlock_closure(old_message, previous);
                        tryWakeupThread(cap, target.cast());
                        fence(Ordering::Release);
                        continue;
                    }
                    if previous != info(&raw const stg_MSG_THROWTO_info) {
                        unlock_closure(old_message, previous);
                        fence(Ordering::Release);
                        continue;
                    }
                    if mask_blocks(target) {
                        unlock_closure(old_message, previous);
                        blocked_throw_to(cap, target, message);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    done_with_message(cap, old_message);
                    raise(cap, target, message);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                BLOCKED_ON_MVAR_VALUE | BLOCKED_ON_MVAR_READ_VALUE => {
                    let mvar = read_ptr(target, TSO_BLOCK_INFO);
                    let mvar_info = load_ptr(mvar, MVAR_INFO, Ordering::Acquire);
                    if mvar_info != info(&raw const stg_MVAR_CLEAN_info)
                        && mvar_info != info(&raw const stg_MVAR_DIRTY_info)
                    {
                        fence(Ordering::Release);
                        continue;
                    }
                    let previous = lock_closure(mvar);
                    let still_blocked = AtomicU32::from_ptr(target.add(TSO_WHY_BLOCKED).cast())
                        .load(Ordering::Acquire) as usize;
                    if (still_blocked != BLOCKED_ON_MVAR_VALUE
                        && still_blocked != BLOCKED_ON_MVAR_READ_VALUE)
                        || read_ptr(target, TSO_BLOCK_INFO) != mvar
                    {
                        unlock_closure(mvar, previous);
                        fence(Ordering::Release);
                        continue;
                    }
                    if read_ptr(target, TSO_LINK) == end_queue() {
                        unlock_closure(mvar, previous);
                        tryWakeupThread(cap, target.cast());
                        fence(Ordering::Release);
                        continue;
                    }
                    if mask_blocks(target) {
                        blocked_throw_to(cap, target, message);
                        unlock_closure(mvar, previous);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    remove_from_mvar_blocked_queue(target);
                    raise(cap, target, message);
                    unlock_closure(mvar, previous);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                BLOCKED_ON_BLACKHOLE_VALUE => {
                    if flags(target) & TSO_BLOCKEX_VALUE != 0 {
                        blocked_throw_to(cap, target, message);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    overwrite_info(
                        read_ptr(target, TSO_BLOCK_INFO),
                        info(&raw const stg_IND_info),
                    );
                    raise(cap, target, message);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                BLOCKED_ON_STM_VALUE => {
                    if mask_blocks(target) {
                        blocked_throw_to(cap, target, message);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    raise(cap, target, message);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE => {
                    #[cfg(ghc_rts_threaded)]
                    {
                        let mut incall = read_ptr(cap.cast(), CAP_SUSPENDED_CCALLS);
                        while !incall.is_null() {
                            if read_ptr(incall, INCALL_SUSPENDED_TSO) == target {
                                let task = read_ptr(incall, INCALL_TASK);
                                if !task.is_null() {
                                    blocked_throw_to(cap, target, message);
                                    if !mask_blocks(target) {
                                        interruptWorkerTask(task.cast());
                                    }
                                    return THROWTO_BLOCKED_VALUE as u32;
                                }
                                break;
                            }
                            incall = read_ptr(incall, INCALL_NEXT);
                        }
                    }
                    blocked_throw_to(cap, target, message);
                    return THROWTO_BLOCKED_VALUE as u32;
                }
                BLOCKED_ON_CCALL_VALUE => {
                    blocked_throw_to(cap, target, message);
                    return THROWTO_BLOCKED_VALUE as u32;
                }
                BLOCKED_ON_READ_VALUE | BLOCKED_ON_WRITE_VALUE | BLOCKED_ON_DELAY_VALUE
                    if !cfg!(ghc_rts_threaded) =>
                {
                    if mask_blocks(target) {
                        blocked_throw_to(cap, target, message);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    unblock_and_append(cap, target);
                    raise(cap, target, message);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                BLOCKED_ON_DO_PROC_VALUE if !cfg!(ghc_rts_threaded) && cfg!(windows) => {
                    if mask_blocks(target) {
                        blocked_throw_to(cap, target, message);
                        return THROWTO_BLOCKED_VALUE as u32;
                    }
                    unblock_and_append(cap, target);
                    raise(cap, target, message);
                    return THROWTO_SUCCESS_VALUE as u32;
                }
                THREAD_MIGRATING_VALUE => {
                    tryWakeupThread(cap, target.cast());
                    fence(Ordering::Release);
                }
                _ => barf(
                    c"throwTo: unrecognised why_blocked (%d)".as_ptr(),
                    reason as i32,
                ),
            }
        }
    }
}

#[inline]
unsafe fn throw_to_single_threaded(
    cap: *mut c_void,
    tso: Ptr,
    exception: Ptr,
    stop_at_atomically: bool,
) {
    unsafe {
        let what_next =
            AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast()).load(Ordering::Relaxed) as usize;
        if what_next == THREAD_COMPLETE_VALUE || what_next == THREAD_KILLED_VALUE {
            return;
        }
        unblock_and_append(cap, tso);
        raiseAsync(
            cap,
            tso.cast(),
            exception.cast(),
            stop_at_atomically,
            ptr::null_mut(),
        );
    }
}

/// Raise in a TSO whose capability the caller owns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn throwToSingleThreaded(cap: *mut c_void, tso: Ptr, exception: Ptr) {
    unsafe { throw_to_single_threaded(cap, tso, exception, false) };
}

/// Raise in an owned TSO and optionally stop at its atomic transaction.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn throwToSingleThreaded_(
    cap: *mut c_void,
    tso: Ptr,
    exception: Ptr,
    stop_at_atomically: bool,
) {
    unsafe { throw_to_single_threaded(cap, tso, exception, stop_at_atomically) };
}

/// Send an exception to the current TSO and release a deferred message.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn throwToSelf(cap: *mut c_void, tso: Ptr, exception: Ptr) {
    unsafe {
        let message = throwTo(cap, tso.cast(), tso.cast(), exception.cast());
        if !message.is_null() {
            unlock_closure(message, info(&raw const stg_MSG_THROWTO_info));
        }
    }
}
