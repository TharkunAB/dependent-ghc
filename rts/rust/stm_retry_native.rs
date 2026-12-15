#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("STM_RETRY_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static stg_ctoi_t_info: u8;
    fn stmAbortTransaction(cap: *mut c_void, trec: *mut u8);
    fn stmFreeAbortedTRec(cap: *mut c_void, trec: *mut u8);
    fn threadStackUnderflow(cap: *mut c_void, tso: *mut u8) -> usize;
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
unsafe fn frame_info(frame: *const u8) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(frame.cast_mut().cast()).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn frame_type(info: *const u8) -> usize {
    unsafe { info.sub(RET_TYPE_BACK).cast::<u32>().read() as usize }
}

#[inline]
unsafe fn frame_words(frame: *const u8, info: *const u8, frame_type: usize) -> usize {
    unsafe {
        if frame_type == RET_FUN_FRAME_TYPE {
            RET_FUN_HEADER_WORDS + frame.add(RET_FUN_SIZE).cast::<usize>().read()
        } else if frame_type == RET_BIG_FRAME_TYPE {
            let offset = info.sub(RET_LAYOUT_BACK).cast::<i32>().read() as isize;
            1 + info.wrapping_offset(offset).cast::<usize>().read()
        } else if frame_type == RET_BCO_FRAME_TYPE {
            let bco = read_ptr(frame, 8);
            2 + bco.add(BCO_BITMAP).cast::<usize>().read()
        } else {
            let bitmap = info.sub(RET_LAYOUT_BACK).cast::<usize>().read();
            1 + (bitmap & BITMAP_SIZE_MASK_VALUE)
        }
    }
}

// Note [Native STM retry scans]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A retry scan stops at an atomically or catchRetry frame. An abort scan
// stops only at atomically. Both scans unwind catchSTM frames and stack
// underflow frames. The stack object records the selected frame before STG
// reloads the thread state.

unsafe fn scan_frames(cap: *mut u8, tso: *mut u8, stop_on_retry: bool) -> usize {
    let mut stack = unsafe { read_ptr(tso, TSO_STACKOBJ) };
    let mut frame = unsafe { read_ptr(stack, STACK_SP) };
    loop {
        let info = unsafe { frame_info(frame) };
        let kind = unsafe { frame_type(info) };
        let next = frame.wrapping_add(unsafe { frame_words(frame, info, kind) } * 8);
        if kind == ATOM_FRAME_TYPE || (stop_on_retry && kind == CATCH_RETRY_FRAME_TYPE) {
            unsafe { write_ptr(stack, STACK_SP, frame) };
            return kind;
        }
        if kind == CATCH_RETRY_FRAME_TYPE {
            unsafe { stmAbortNestedCatchRetryTransaction(cap, tso, frame) };
        } else if kind == CATCH_STM_FRAME_TYPE {
            let trec = unsafe { read_ptr(tso, TSO_TREC) };
            let outer = unsafe { read_ptr(trec, TREC_OUTER) };
            unsafe {
                stmAbortTransaction(cap.cast(), trec);
                stmFreeAbortedTRec(cap.cast(), trec);
                write_ptr(tso, TSO_TREC, outer);
            }
        } else if kind == UNDERFLOW_FRAME_TYPE {
            unsafe {
                write_ptr(stack, STACK_SP, frame);
                threadStackUnderflow(cap.cast(), tso);
                stack = read_ptr(tso, TSO_STACKOBJ);
                frame = read_ptr(stack, STACK_SP);
            }
            continue;
        } else if unsafe { read_ptr(frame, 0) } == (&raw const stg_ctoi_t_info).cast_mut() {
            let spill = unsafe { frame.add(CTOI_SPILL_WORD * 8).cast::<usize>().read() };
            unsafe { tso.add(TSO_TUPLE_SPILL).cast::<usize>().write(spill) };
        }
        frame = next;
    }
}

/// Find the stack frame that handles retry.
///
/// # Safety
///
/// The caller must own the capability and pass its current TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn findRetryFrameHelper(cap: *mut u8, tso: *mut u8) -> usize {
    unsafe { scan_frames(cap, tso, true) }
}

/// Find the outer atomically frame and abort nested STM frames.
///
/// # Safety
///
/// The caller must own the capability and pass its current TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn findAtomicallyFrameHelper(cap: *mut u8, tso: *mut u8) -> usize {
    unsafe { scan_frames(cap, tso, false) }
}

/// Abort the first catchRetry branch during stack unwinding.
///
/// # Safety
///
/// The caller must own the capability and pass a catchRetry frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stmAbortNestedCatchRetryTransaction(
    cap: *mut u8,
    tso: *mut u8,
    frame: *mut u8,
) {
    if unsafe { frame.add(CATCH_RETRY_RUNNING).cast::<usize>().read() } != 0 {
        return;
    }
    let trec = unsafe { read_ptr(tso, TSO_TREC) };
    let outer = unsafe { read_ptr(trec, TREC_OUTER) };
    unsafe {
        stmAbortTransaction(cap.cast(), trec);
        stmFreeAbortedTRec(cap.cast(), trec);
        write_ptr(tso, TSO_TREC, outer);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stm_retry_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { read_ptr(base, REG_CURRENT_NURSERY) };
    if unsafe { read_ptr(nursery, NURSERY_LINK) }.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

core::arch::global_asm!(".hidden ghc_rust_stm_retry_gc_needed");

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_abort
    .type stg_abort, @function
stg_abort:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_stm_retry_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lstm_abort_gc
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
    call findAtomicallyFrameHelper@PLT
    addq $8, %rsp
    subq $40, %rsp
    movq %r13, %rdi
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq 0(%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    addq $40, %rsp
    movq {current_tso}(%r13), %r11
    movq {tso_trec}(%r11), %rsi
    movq {trec_outer}(%rsi), %rsi
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call stmStartTransaction@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movq %rax, {tso_trec}(%r11)
    movq {atom_code}(%rbp), %rbx
    jmp stg_ap_v_fast@PLT
.Lstm_abort_gc:
    movq $0, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lstm_abort_gc_info(%rip), %rax
    movq %rax, (%rbp)
    leaq stg_abort(%rip), %rax
    movq %rax, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_abort, .-stg_abort

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lstm_abort_gc_info:
    movq 8(%rbp), %r11
    addq $16, %rbp
    jmp *%r11

    .globl stg_block_stmwait
    .type stg_block_stmwait, @function
stg_block_stmwait:
    leaq -{cap_reg_offset}(%r13), %rdi
    subq $8, %rsp
    call stmWaitUnlock@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSched@PLT
    .size stg_block_stmwait, .-stg_block_stmwait
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_trec = const TSO_TREC,
    trec_outer = const TREC_OUTER,
    atom_code = const ATOM_CODE,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    tso_what_next = const TSO_WHAT_NEXT,
    reg_ret = const REG_RET,
    thread_run_ghc = const THREAD_RUN_GHC_VALUE,
    thread_blocked = const THREAD_BLOCKED_VALUE,
    options(att_syntax)
);
