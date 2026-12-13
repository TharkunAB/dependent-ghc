#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("BLACKHOLE_SCHED_LAYOUT_RS"));

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_BLACKHOLE_info: u8;
    static __stg_EAGER_BLACKHOLE_info: u8;
    static stg_CAF_BLACKHOLE_info: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_IND_info: u8;
    static stg_TSO_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    static stg_MSG_TRY_WAKEUP_info: u8;
    static stg_MSG_NULL_info: u8;
    static n_capabilities: u32;
    static mut nonmoving_write_barrier_enabled: usize;
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn sendMessage(from: *mut c_void, to: *mut c_void, msg: *mut c_void);
    fn dirty_TSO(cap: *mut c_void, tso: *mut u8);
    fn promoteInRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushClosure(cap: *mut c_void, closure: *mut c_void);
    fn sched_yield() -> i32;
}

#[inline]
unsafe fn read_ptr(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

#[inline]
unsafe fn load_ptr(base: *mut u8, offset: usize, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).load(order) }
}

#[inline]
unsafe fn store_ptr(base: *mut u8, offset: usize, value: *mut u8, order: Ordering) {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).store(value, order) }
}

#[inline]
fn end_queue() -> *mut u8 {
    ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
fn nonmoving_barrier_enabled() -> bool {
    unsafe {
        AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed) != 0
    }
}

#[inline]
fn blackhole_info(info: *mut u8) -> bool {
    info == ptr::addr_of!(stg_BLACKHOLE_info).cast_mut()
        || info == ptr::addr_of!(__stg_EAGER_BLACKHOLE_info).cast_mut()
        || info == ptr::addr_of!(stg_CAF_BLACKHOLE_info).cast_mut()
}

#[inline]
unsafe fn is_runnable(tso: *mut u8) -> bool {
    unsafe {
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed)
            == NOT_BLOCKED as u32
    }
}

#[inline]
unsafe fn promote_owner(cap: *mut c_void, owner: *mut u8, waiter: *mut u8) {
    unsafe {
        if is_runnable(owner)
            && owner.add(TSO_ID).cast::<u64>().read() != waiter.add(TSO_ID).cast::<u64>().read()
        {
            promoteInRunQueue(cap, owner.cast());
        }
    }
}

// Note [Blackhole queue publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A new blocking queue joins its owner's list before the blackhole points
// to it. Dirty the owner before the release store to its list head. Store
// the blackhole indirectee with release ordering after the queue is ready.

/// Route a blackhole message or add it to the owner's blocking queue.
///
/// Return zero if the caller can retry entering the blackhole. Return one
/// if this function queued or forwarded the message.
///
/// # Safety
///
/// `cap` must be the current capability. `msg` must be a live, initialized
/// `MessageBlackHole` owned by the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn messageBlackHole(cap: *mut c_void, msg: *mut u8) -> u32 {
    unsafe {
        let bh = read_ptr(msg, MSG_BH).map_addr(|addr| addr & !7);
        let bh_info = load_ptr(bh, CLOSURE_INFO, Ordering::Acquire);
        if !blackhole_info(bh_info) && bh_info != ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
            return 0;
        }

        if cfg!(ghc_rts_threaded) && bh_info == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
            while load_ptr(bh, CLOSURE_INFO, Ordering::Acquire)
                == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut()
            {
                core::hint::spin_loop();
            }
        }

        let p = loop {
            let p = load_ptr(bh, INDIRECTEE, Ordering::Acquire).map_addr(|addr| addr & !7);
            if load_ptr(p, CLOSURE_INFO, Ordering::Relaxed)
                != ptr::addr_of!(stg_IND_info).cast_mut()
            {
                break p;
            }
        };
        let info = load_ptr(p, CLOSURE_INFO, Ordering::Relaxed);
        if info == ptr::addr_of!(stg_TSO_info).cast_mut() {
            let owner = p;
            if cfg!(ghc_rts_threaded) {
                let owner_cap = load_ptr(owner, TSO_CAP, Ordering::Relaxed);
                if owner_cap != cap.cast() {
                    sendMessage(cap, owner_cap.cast(), msg.cast());
                    return 1;
                }
            }

            let bq = allocate(cap, BQ_WORDS);
            write_ptr(bq, BQ_BH, bh);
            write_ptr(bq, BQ_QUEUE, msg);
            write_ptr(bq, BQ_OWNER, owner);
            write_ptr(msg, MSG_LINK, end_queue());
            write_ptr(bq, BQ_LINK, read_ptr(owner, TSO_BQ));
            write_ptr(
                bq,
                CLOSURE_INFO,
                ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).cast_mut(),
            );
            dirty_TSO(cap, owner);
            store_ptr(owner, TSO_BQ, bq, Ordering::Release);

            promote_owner(cap, owner, read_ptr(msg, MSG_TSO));
            store_ptr(bh, INDIRECTEE, bq, Ordering::Release);
            if nonmoving_barrier_enabled() {
                updateRemembSetPushClosure(cap, p.cast());
            }
            recordClosureMutated(cap, bh.cast());
            return 1;
        }

        if info == ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info).cast_mut()
            || info == ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).cast_mut()
        {
            let bq = p;
            let owner = read_ptr(bq, BQ_OWNER);
            if cfg!(ghc_rts_threaded) {
                let owner_cap = load_ptr(owner, TSO_CAP, Ordering::Relaxed);
                if owner_cap != cap.cast() {
                    sendMessage(cap, owner_cap.cast(), msg.cast());
                    return 1;
                }
            }

            let previous = read_ptr(bq, BQ_QUEUE);
            if nonmoving_barrier_enabled() {
                updateRemembSetPushClosure(cap, previous.cast());
            }
            write_ptr(msg, MSG_LINK, previous);
            write_ptr(bq, BQ_QUEUE, msg);
            recordClosureMutated(cap, msg.cast());
            if info == ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info).cast_mut() {
                store_ptr(
                    bq,
                    CLOSURE_INFO,
                    ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).cast_mut(),
                    Ordering::Relaxed,
                );
                recordClosureMutated(cap, bq.cast());
            }
            promote_owner(cap, owner, read_ptr(msg, MSG_TSO));
            return 1;
        }
        0
    }
}

#[inline]
unsafe fn lock_closure(closure: *mut u8) -> *mut u8 {
    unsafe {
        let info = AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast());
        if !cfg!(ghc_rts_threaded)
            || AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut()).load(Ordering::Relaxed)
                == 1
        {
            return info.load(Ordering::Relaxed);
        }
        loop {
            for _ in 0..SPIN_COUNT_RTS {
                let previous = info.swap(
                    ptr::addr_of!(stg_WHITEHOLE_info).cast_mut(),
                    Ordering::SeqCst,
                );
                if previous != ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                    return previous;
                }
                core::hint::spin_loop();
            }
            sched_yield();
        }
    }
}

// Note [Wakeup and block reason]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The block reason protects the block-info union. Read it with acquire.
// Add a runnable TSO to the run queue before clearing its block reason
// with a release store.

/// Wake a TSO if its current block reason allows it.
///
/// # Safety
///
/// `cap` and `tso` must be live. The caller must own `cap`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tryWakeupThread(cap: *mut c_void, tso: *mut u8) {
    unsafe {
        if cfg!(ghc_rts_threaded) {
            let owner = load_ptr(tso, TSO_CAP, Ordering::Relaxed);
            if owner != cap.cast() {
                let msg = allocate(cap, WAKE_MSG_WORDS);
                write_ptr(msg, WAKE_MSG_TSO, tso);
                write_ptr(
                    msg,
                    CLOSURE_INFO,
                    ptr::addr_of!(stg_MSG_TRY_WAKEUP_info).cast_mut(),
                );
                sendMessage(cap, owner.cast(), msg.cast());
                return;
            }
        }

        let reason = AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire)
            as usize
            & WHY_BLOCKED_MASK;
        if reason == BLOCKED_ON_MVAR || reason == BLOCKED_ON_MVAR_READ {
            if read_ptr(tso, TSO_LINK) != end_queue() {
                return;
            }
        } else if reason == BLOCKED_ON_MSG_THROWTO {
            let message = read_ptr(tso, TSO_BLOCK_INFO);
            let previous = lock_closure(message);
            store_ptr(message, CLOSURE_INFO, previous, Ordering::Release);
            if previous != ptr::addr_of!(stg_MSG_NULL_info).cast_mut() {
                return;
            }
            let stack = read_ptr(tso, TSO_STACKOBJ);
            let sp = read_ptr(stack, STACK_SP);
            write_ptr(
                stack,
                STACK_SP,
                sp.wrapping_add(3 * core::mem::size_of::<usize>()),
            );
        } else if reason != BLOCKED_ON_STM
            && reason != BLOCKED_ON_BLACKHOLE
            && reason != THREAD_MIGRATING
        {
            return;
        }

        appendToRunQueue(cap, tso.cast());
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
            .store(NOT_BLOCKED as u32, Ordering::Release);
    }
}

// These messages are data. Entering either one is an RTS error.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 2
    .long 50
    .long 0
    .globl stg_MSG_TRY_WAKEUP_info
    .type stg_MSG_TRY_WAKEUP_info, @function
stg_MSG_TRY_WAKEUP_info:
    subq $8, %rsp
    leaq .Lentered_wakeup(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_TRY_WAKEUP_info, .-stg_MSG_TRY_WAKEUP_info

    .balign 8
    .quad 1
    .long 50
    .long 0
    .globl stg_MSG_NULL_info
    .type stg_MSG_NULL_info, @function
stg_MSG_NULL_info:
    subq $8, %rsp
    leaq .Lentered_null(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_NULL_info, .-stg_MSG_NULL_info

    .section .rodata
.Lentered_wakeup:
    .asciz "MSG_TRY_WAKEUP object (%p) entered!"
.Lentered_null:
    .asciz "MSG_NULL object (%p) entered!"
"#,
    options(att_syntax)
);
