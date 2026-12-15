#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_int, c_void};
use core::mem::size_of;
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU16, AtomicU32, AtomicUsize, Ordering};

include!(env!("EXCEPTION_CORE_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = size_of::<usize>();

const RETRY_UNWIND: usize = 0;
const STOP_THREAD: usize = 1;
const APPLY_VOID: usize = 2;
const APPLY_HANDLER: usize = 3;
const APPLY_BREAKPOINT: usize = 4;

#[repr(C)]
struct RaiseAction {
    sp: Ptr,
    value: Ptr,
    kind: usize,
}

#[unsafe(no_mangle)]
pub static no_break_on_exception: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    static stg_NO_TREC_closure: u8;
    static stg_enter_info: u8;
    static stg_unmaskAsyncExceptionszh_ret_info: u8;
    static stg_ap_n_info: u8;
    static stg_ap_ppv_info: u8;
    static stg_raise_ret_info: u8;
    static ghc_hs_iface: *mut u8;
    static mut rts_stop_on_exception: c_int;
    static mut rts_breakpoint_io_action: *mut c_void;
    static mut UNKNOWN_CALL_ctr: isize;
    static mut SLOW_CALL_fast_pv_ctr: isize;

    fn stmValidateNestOfTransactions(cap: Ptr, trec: Ptr, optimistic: c_int) -> c_int;
    fn stmAbortTransaction(cap: Ptr, trec: Ptr);
    fn stmFreeAbortedTRec(cap: Ptr, trec: Ptr);
    fn stmStartTransaction(cap: Ptr, outer: Ptr) -> Ptr;
    fn deRefStablePtr(stable: *mut c_void) -> Ptr;
}

core::arch::global_asm!(".hidden ghc_rust_raise_dispatch");

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
unsafe fn write_ptr(base: Ptr, offset: usize, value: Ptr) {
    unsafe { base.add(offset).cast::<Ptr>().write(value) }
}

#[inline]
unsafe fn tick(counter: *mut isize) {
    if TICKY_ENABLED != 0 {
        unsafe { counter.write(counter.read().wrapping_add(1)) };
    }
}

// Note [Native synchronous exception dispatch]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The C stack scanner saves the first catch, atomically, or stop frame in
// the TSO stack object. The STG entry reloads that stack before this helper
// changes it. A valid transaction is removed and scanning starts again.
// A handler is applied with asynchronous exceptions masked. A stop frame
// leaves an enter frame and the exception for the collector.

/// Select the STG continuation after the C stack scanner stops.
///
/// # Safety
///
/// `base` must be the current register table. `sp` must point to the frame
/// returned by `raiseExceptionHelper`, and `exception` must remain live.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_raise_dispatch(
    base: Ptr,
    exception: Ptr,
    frame_type: usize,
    sp: Ptr,
) -> RaiseAction {
    unsafe {
        let tso = read_ptr(base, REG_CURRENT_TSO);
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        if frame_type == ATOM_FRAME_TYPE {
            let trec = read_ptr(tso, TSO_TREC);
            let valid = stmValidateNestOfTransactions(cap, trec, 0) != 0;
            stmAbortTransaction(cap, trec);
            stmFreeAbortedTRec(cap, trec);
            write_ptr(tso, TSO_TREC, (&raw const stg_NO_TREC_closure).cast_mut());
            if valid {
                return RaiseAction {
                    sp: sp.wrapping_add(ATOM_FRAME_BYTES),
                    value: exception,
                    kind: RETRY_UNWIND,
                };
            }
            let new_trec = stmStartTransaction(cap, (&raw const stg_NO_TREC_closure).cast_mut());
            write_ptr(tso, TSO_TREC, new_trec);
            return RaiseAction {
                sp,
                value: read_ptr(sp, ATOM_CODE),
                kind: APPLY_VOID,
            };
        }

        if no_break_on_exception.swap(0, Ordering::Relaxed) == 0 {
            let stop = AtomicI32::from_ptr(&raw mut rts_stop_on_exception);
            let flags = AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast());
            if stop.load(Ordering::Relaxed) != 0
                || flags.load(Ordering::Relaxed) & (TSO_STOP_ON_EXCEPTION_VALUE as u32) != 0
            {
                stop.store(0, Ordering::Relaxed);
                flags.fetch_and(!(TSO_STOP_ON_EXCEPTION_VALUE as u32), Ordering::Relaxed);
                let stable =
                    AtomicPtr::from_ptr(&raw mut rts_breakpoint_io_action).load(Ordering::Relaxed);
                let action = deRefStablePtr(stable);
                let iface = AtomicPtr::from_ptr((&raw const ghc_hs_iface).cast_mut())
                    .load(Ordering::Relaxed);
                let true_closure = read_ptr(iface, IFACE_TRUE);
                let new_sp = sp.wrapping_sub(11 * WORD_BYTES);
                write_ptr(new_sp, 10 * WORD_BYTES, exception);
                write_ptr(
                    new_sp,
                    9 * WORD_BYTES,
                    (&raw const stg_raise_ret_info).cast_mut(),
                );
                write_ptr(new_sp, 8 * WORD_BYTES, exception);
                write_ptr(new_sp, 7 * WORD_BYTES, true_closure);
                write_ptr(
                    new_sp,
                    6 * WORD_BYTES,
                    (&raw const stg_ap_ppv_info).cast_mut(),
                );
                write_ptr(new_sp, 5 * WORD_BYTES, core::ptr::null_mut());
                write_ptr(
                    new_sp,
                    4 * WORD_BYTES,
                    (&raw const stg_ap_n_info).cast_mut(),
                );
                write_ptr(new_sp, 3 * WORD_BYTES, core::ptr::null_mut());
                write_ptr(
                    new_sp,
                    2 * WORD_BYTES,
                    (&raw const stg_ap_n_info).cast_mut(),
                );
                write_ptr(new_sp, WORD_BYTES, core::ptr::null_mut());
                return RaiseAction {
                    sp: new_sp,
                    value: action,
                    kind: APPLY_BREAKPOINT,
                };
            }
        }

        if frame_type == STOP_FRAME_TYPE {
            let stack = read_ptr(tso, TSO_STACKOBJ);
            let words = stack.add(STACK_SIZE).cast::<u32>().read() as usize;
            let new_sp = stack
                .wrapping_add(STACK_WORDS + words * WORD_BYTES)
                .wrapping_sub(2 * WORD_BYTES);
            write_ptr(new_sp, 0, (&raw const stg_enter_info).cast_mut());
            write_ptr(new_sp, WORD_BYTES, exception);
            AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
                .store(THREAD_KILLED_VALUE as u16, Ordering::Relaxed);
            return RaiseAction {
                sp: new_sp,
                value: exception,
                kind: STOP_THREAD,
            };
        }

        let handler = if frame_type == CATCH_FRAME_TYPE {
            read_ptr(sp, CATCH_HANDLER)
        } else {
            read_ptr(sp, CATCH_STM_HANDLER)
        };
        let mut next_sp;
        if frame_type == CATCH_FRAME_TYPE {
            next_sp = sp.wrapping_add(CATCH_FRAME_BYTES);
            let flags = AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast());
            let old = flags.load(Ordering::Relaxed);
            if old & (TSO_BLOCKEX_VALUE as u32) == 0 {
                next_sp = next_sp.wrapping_sub(WORD_BYTES);
                write_ptr(
                    next_sp,
                    0,
                    (&raw const stg_unmaskAsyncExceptionszh_ret_info).cast_mut(),
                );
            }
            if old & ((TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32)
                != TSO_BLOCKEX_VALUE as u32
            {
                flags.store(
                    old | (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32,
                    Ordering::Relaxed,
                );
            }
        } else {
            let trec = read_ptr(tso, TSO_TREC);
            let outer = read_ptr(trec, TREC_OUTER);
            stmAbortTransaction(cap, trec);
            stmFreeAbortedTRec(cap, trec);
            write_ptr(tso, TSO_TREC, outer);
            next_sp = sp.wrapping_add(CATCH_STM_FRAME_BYTES);
        }
        next_sp = next_sp.wrapping_sub(2 * WORD_BYTES);
        write_ptr(next_sp, WORD_BYTES, exception);
        tick(&raw mut UNKNOWN_CALL_ctr);
        tick(&raw mut SLOW_CALL_fast_pv_ctr);
        RaiseAction {
            sp: next_sp,
            value: handler,
            kind: APPLY_HANDLER,
        }
    }
}

// The native STG convention uses R1 in rbx, R2 in r14, Sp in rbp, Hp in
// r12, SpLim in r15, and BaseReg in r13.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_gc_prim
    .type stg_gc_prim, @function
stg_gc_prim:
    subq $16, %rbp
    leaq .Lexception_gc_prim_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_gc_prim, .-stg_gc_prim

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lexception_gc_prim_info:
    movq 8(%rbp), %r11
    addq $16, %rbp
    jmp *%r11

    .globl stg_killMyself
    .type stg_killMyself, @function
stg_killMyself:
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call throwToSingleThreaded@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    cmpw ${thread_killed}, {tso_what_next}(%r11)
    je .Lexception_kill_finished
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
.Lexception_kill_finished:
    jmp stg_threadFinished@PLT
    .size stg_killMyself, .-stg_killMyself

    .balign 8
    .quad 1
    .long {thunk_type}
    .long 0
    .globl stg_raise_info
    .type stg_raise_info, @function
stg_raise_info:
    movq {thunk_exception}(%rbx), %rbx
    jmp stg_raisezh
    .size stg_raise_info, .-stg_raise_info

    .balign 8
    .quad 1
    .long {ret_small_type}
    .long 0
    .globl stg_raise_ret_info
    .type stg_raise_ret_info, @function
stg_raise_ret_info:
    movq no_break_on_exception@GOTPCREL(%rip), %r11
    movq $1, (%r11)
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp stg_raisezh
    .size stg_raise_ret_info, .-stg_raise_ret_info

    .globl stg_raisezh
    .type stg_raisezh, @function
stg_raisezh:
.Lexception_raise_scan:
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    movq %r13, %rdi
    movq {current_tso}(%r13), %rsi
    movq %rbx, %rdx
    subq $8, %rsp
    call raiseExceptionHelper@PLT
    addq $8, %rsp
    movq %rax, %r14
    movq %r13, %rdi
    subq $40, %rsp
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq (%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    addq $40, %rsp
    subq $40, %rsp
    movq %rsp, %rdi
    movq %r13, %rsi
    movq %rbx, %rdx
    movq %r14, %rcx
    movq %rbp, %r8
    call ghc_rust_raise_dispatch
    movq (%rsp), %rbp
    movq 8(%rsp), %rbx
    movq 16(%rsp), %r11
    addq $40, %rsp
    cmpq $0, %r11
    je .Lexception_raise_scan
    cmpq $1, %r11
    je .Lexception_raise_stop
    cmpq $2, %r11
    je .Lexception_raise_void
    cmpq $3, %r11
    je .Lexception_raise_handler
    jmp stg_ap_n_info@PLT
.Lexception_raise_stop:
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    jmp stg_threadFinished@PLT
.Lexception_raise_void:
    jmp stg_ap_v_fast@PLT
.Lexception_raise_handler:
    jmp stg_ap_pv_info@PLT
    .size stg_raisezh, .-stg_raisezh
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_what_next = const TSO_WHAT_NEXT,
    cap_reg_offset = const CAP_REG_OFFSET,
    thread_killed = const THREAD_KILLED_VALUE,
    ret_small_type = const RET_SMALL_TYPE,
    thunk_type = const THUNK_1_0_TYPE,
    thunk_exception = const THUNK_EXCEPTION,
    options(att_syntax)
);
