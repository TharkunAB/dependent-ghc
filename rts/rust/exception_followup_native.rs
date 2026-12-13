#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::hint::spin_loop;
use core::sync::atomic::{AtomicPtr, AtomicU16, AtomicU32, AtomicUsize, Ordering};

include!(env!("EXCEPTION_FOLLOWUP_LAYOUT_RS"));

unsafe extern "C" {
    static n_capabilities: u32;
    static nonmoving_write_barrier_enabled: usize;
    static stg_WHITEHOLE_info: u8;
    static stg_MSG_THROWTO_info: u8;
    static stg_MSG_NULL_info: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn throwToMsg(cap: *mut c_void, message: *mut c_void) -> u32;
    fn throwToSingleThreaded(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
    fn tryWakeupThread(cap: *mut c_void, tso: *mut c_void);
    fn updateRemembSetPushMessageThrowTo(cap: *mut c_void, message: *mut c_void);
    fn yieldThread();
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosure(closure: *mut c_void);
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

#[inline]
unsafe fn info_slot(message: *mut u8) -> &'static AtomicPtr<u8> {
    unsafe { AtomicPtr::from_ptr(message.add(MSG_INFO).cast()) }
}

#[inline]
fn end_queue() -> *mut u8 {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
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
unsafe fn lock_message(message: *mut u8) -> *mut u8 {
    let slot = unsafe { info_slot(message) };
    if !cfg!(ghc_rts_threaded)
        || unsafe {
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
        } == 1
    {
        return slot.load(Ordering::Relaxed);
    }
    let whitehole = (&raw const stg_WHITEHOLE_info).cast_mut();
    loop {
        for _ in 0..SPIN_COUNT_VALUE {
            let previous = slot.swap(whitehole, Ordering::SeqCst);
            if previous != whitehole {
                return previous;
            }
            spin_loop();
        }
        unsafe { yieldThread() };
    }
}

#[inline]
unsafe fn done_with_message(cap: *mut c_void, message: *mut u8) {
    unsafe {
        if barrier_enabled() {
            updateRemembSetPushMessageThrowTo(cap, message.cast());
        }
        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(message.cast());
        info_slot(message).store((&raw const stg_MSG_NULL_info).cast_mut(), Ordering::Release);
    }
}

// Note [Native blocked exception messages]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A throwTo message starts locked. Its sender keeps the lock while it
// records the blocked state. The target capability owns the blocked queue.
// Queue removal precedes message completion and source-thread wakeup.

/// Send an asynchronous exception or return its locked message to the caller.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn throwTo(
    cap: *mut c_void,
    source: *mut c_void,
    target: *mut c_void,
    exception: *mut c_void,
) -> *mut c_void {
    unsafe {
        let message = allocate(cap, MSG_WORDS);
        info_slot(message).store(
            (&raw const stg_WHITEHOLE_info).cast_mut(),
            Ordering::Relaxed,
        );
        write_ptr(message, MSG_SOURCE, source.cast());
        write_ptr(message, MSG_TARGET, target.cast());
        write_ptr(message, MSG_EXCEPTION, exception.cast());
        if throwToMsg(cap, message.cast()) == THROWTO_SUCCESS_VALUE as u32 {
            info_slot(message).store(
                (&raw const stg_MSG_THROWTO_info).cast_mut(),
                Ordering::Relaxed,
            );
            core::ptr::null_mut()
        } else {
            message.cast()
        }
    }
}

/// Wake all senders waiting on the target's blocked exception queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn awakenBlockedExceptionQueue(cap: *mut c_void, tso: *mut u8) {
    unsafe {
        let mut message = read_ptr(tso, TSO_BLOCKED_EXCEPTIONS);
        while message != end_queue() {
            let next = read_ptr(message, MSG_LINK);
            let info = lock_message(message);
            if info == (&raw const stg_MSG_NULL_info).cast_mut() {
                info_slot(message).store(info, Ordering::Release);
            } else {
                let source = read_ptr(message, MSG_SOURCE);
                done_with_message(cap, message);
                tryWakeupThread(cap, source.cast());
            }
            message = next;
        }
        write_ptr(tso, TSO_BLOCKED_EXCEPTIONS, end_queue());
    }
}

/// Deliver one waiting exception when the target can receive it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn maybePerformBlockedException(cap: *mut c_void, tso: *mut u8) -> i32 {
    unsafe {
        let what_next =
            AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast()).load(Ordering::Relaxed) as usize;
        let head = read_ptr(tso, TSO_BLOCKED_EXCEPTIONS);
        if what_next == THREAD_COMPLETE_VALUE || what_next == THREAD_FINISHED_VALUE {
            if head != end_queue() {
                awakenBlockedExceptionQueue(cap, tso);
                return 1;
            }
            return 0;
        }
        if head == end_queue() {
            return 0;
        }
        let flags = AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()).load(Ordering::Relaxed) as usize;
        let why = AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed)
            as usize
            & WHY_MASK;
        let interruptible = matches!(
            why,
            BLOCKED_ON_MVAR_VALUE
                | BLOCKED_ON_MVAR_READ_VALUE
                | BLOCKED_ON_MSG_THROWTO_VALUE
                | BLOCKED_ON_STM_VALUE
                | BLOCKED_ON_READ_VALUE
                | BLOCKED_ON_WRITE_VALUE
                | BLOCKED_ON_DELAY_VALUE
        );
        if flags & TSO_BLOCKEX_VALUE != 0
            && (flags & TSO_INTERRUPTIBLE_VALUE == 0 || !interruptible)
        {
            return 0;
        }
        loop {
            let message = read_ptr(tso, TSO_BLOCKED_EXCEPTIONS);
            if message == end_queue() {
                return 0;
            }
            let info = lock_message(message);
            write_ptr(tso, TSO_BLOCKED_EXCEPTIONS, read_ptr(message, MSG_LINK));
            if info == (&raw const stg_MSG_NULL_info).cast_mut() {
                info_slot(message).store(info, Ordering::Release);
                continue;
            }
            let target = read_ptr(message, MSG_TARGET);
            let exception = read_ptr(message, MSG_EXCEPTION);
            let source = read_ptr(message, MSG_SOURCE);
            throwToSingleThreaded(cap, target.cast(), exception.cast());
            done_with_message(cap, message);
            tryWakeupThread(cap, source.cast());
            return 1;
        }
    }
}

core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long {ret_small_type}
    .long 0
    .globl stg_maskAsyncExceptionszh_ret_info
    .type stg_maskAsyncExceptionszh_ret_info, @object
stg_maskAsyncExceptionszh_ret_info:
    movq {current_tso}(%r13), %r11
    orl ${both_bits}, {tso_flags}(%r11)
    addq $8, %rbp
    jmp *(%rbp)
    .size stg_maskAsyncExceptionszh_ret_info, .-stg_maskAsyncExceptionszh_ret_info

    .balign 8
    .quad 0
    .long {ret_small_type}
    .long 0
    .globl stg_maskUninterruptiblezh_ret_info
    .type stg_maskUninterruptiblezh_ret_info, @object
stg_maskUninterruptiblezh_ret_info:
    movq {current_tso}(%r13), %r11
    orl ${blockex}, {tso_flags}(%r11)
    andl ${clear_interruptible}, {tso_flags}(%r11)
    addq $8, %rbp
    jmp *(%rbp)
    .size stg_maskUninterruptiblezh_ret_info, .-stg_maskUninterruptiblezh_ret_info

    .balign 8
    .quad 0
    .long {ret_small_type}
    .long 0
    .globl stg_unmaskAsyncExceptionszh_ret_info
    .type stg_unmaskAsyncExceptionszh_ret_info, @object
stg_unmaskAsyncExceptionszh_ret_info:
    movq {current_tso}(%r13), %r11
    andl ${clear_both}, {tso_flags}(%r11)
    movq {tso_blocked_exceptions}(%r11), %rax
    movq stg_END_TSO_QUEUE_closure@GOTPCREL(%rip), %r10
    cmpq %r10, %rax
    je .Lunmask_ret_done
    leaq -16(%rbp), %r11
    cmpq %r15, %r11
    jb .Lunmask_ret_gc
    subq $16, %rbp
    movq stg_ret_p_info@GOTPCREL(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    subq $8, %rsp
    call maybePerformBlockedException@PLT
    addq $8, %rsp
    testl %eax, %eax
    je .Lunmask_ret_no_exception
    movq {current_tso}(%r13), %r11
    cmpw ${thread_killed}, {tso_what_next}(%r11)
    je .Lunmask_ret_killed
    movq %r13, %rdi
    subq $40, %rsp
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq (%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    movq 24(%rsp), %r11
    addq $40, %rsp
    jmp *%r11
.Lunmask_ret_killed:
    jmp stg_threadFinished@PLT
.Lunmask_ret_no_exception:
    addq $16, %rbp
.Lunmask_ret_done:
    addq $8, %rbp
    jmp *(%rbp)
.Lunmask_ret_gc:
    movq stg_unmaskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r14
    jmp stg_gc_prim_p_ll@PLT
    .size stg_unmaskAsyncExceptionszh_ret_info, .-stg_unmaskAsyncExceptionszh_ret_info

    .balign 8
    .quad 2
    .long {ret_small_type}
    .long 0
    .globl stg_block_throwto_info
    .type stg_block_throwto_info, @object
stg_block_throwto_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp stg_killThreadzh@PLT
    .size stg_block_throwto_info, .-stg_block_throwto_info

    .globl stg_block_throwto_finally
    .type stg_block_throwto_finally, @function
stg_block_throwto_finally:
    movq {current_tso}(%r13), %r11
    movq {tso_block_info}(%r11), %r11
    movq (%r11), %rax
    movq stg_WHITEHOLE_info@GOTPCREL(%rip), %r10
    cmpq %r10, %rax
    jne .Lblock_throwto_return
    movq stg_MSG_THROWTO_info@GOTPCREL(%rip), %r10
    movq %r10, (%r11)
.Lblock_throwto_return:
    jmp StgReturn@PLT
    .size stg_block_throwto_finally, .-stg_block_throwto_finally

    .globl stg_block_throwto
    .type stg_block_throwto, @function
stg_block_throwto:
    subq $24, %rbp
    movq stg_block_throwto_info@GOTPCREL(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    movq stg_block_throwto_finally@GOTPCREL(%rip), %r14
    jmp stg_returnToSchedButFirst@PLT
    .size stg_block_throwto, .-stg_block_throwto
"#,
    current_tso = const REG_CURRENT_TSO,
    reg_ret = const REG_RET,
    tso_flags = const TSO_FLAGS,
    tso_what_next = const TSO_WHAT_NEXT,
    tso_blocked_exceptions = const TSO_BLOCKED_EXCEPTIONS,
    tso_block_info = const TSO_BLOCK_INFO,
    cap_reg_offset = const CAP_REG_OFFSET,
    ret_small_type = const RET_SMALL_TYPE,
    thread_run_ghc = const THREAD_RUN_GHC_VALUE,
    thread_blocked = const THREAD_BLOCKED_VALUE,
    thread_killed = const THREAD_KILLED_VALUE,
    blockex = const TSO_BLOCKEX_VALUE,
    both_bits = const (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE),
    clear_interruptible = const (!(TSO_INTERRUPTIBLE_VALUE as u32)),
    clear_both = const (!((TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32)),
    options(att_syntax)
);
