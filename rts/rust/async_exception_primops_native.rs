#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

include!(env!("ASYNC_EXCEPTION_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static nonmoving_write_barrier_enabled: usize;
    fn throwTo(
        cap: *mut c_void,
        source: *mut c_void,
        target: *mut c_void,
        exception: *mut c_void,
    ) -> *mut u8;
    fn updateRemembSetPushClosure_(base: *mut c_void, old: *mut c_void);
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

// Note [Native async-exception primop entries]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The mask entries use the existing return frames to restore the previous
// state. Their stack checks use the one-pointer GC restart entry. The kill
// entry uses the two-pointer restart entry before throwTo can allocate.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_async_exception_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { read_ptr(base, REG_CURRENT_NURSERY) };
    if unsafe { read_ptr(nursery, NURSERY_LINK) }.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_async_exception_kill_other(
    base: *mut u8,
    target: *mut u8,
    exception: *mut u8,
) -> bool {
    unsafe {
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        let source = read_ptr(base, REG_CURRENT_TSO);
        let message = throwTo(cap.cast(), source.cast(), target.cast(), exception.cast());
        if message.is_null() {
            return false;
        }
        let block_info = source.add(TSO_BLOCK_INFO).cast::<*mut u8>();
        if cfg!(ghc_rts_threaded)
            && AtomicUsize::from_ptr((&raw const nonmoving_write_barrier_enabled).cast_mut())
                .load(Ordering::Relaxed)
                != 0
        {
            updateRemembSetPushClosure_(base.cast(), block_info.read().cast());
        }
        block_info.write(message);
        AtomicU32::from_ptr(source.add(TSO_WHY_BLOCKED).cast())
            .store(BLOCKED_ON_MSG_THROWTO_VALUE as u32, Ordering::Release);
        true
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_async_exception_gc_needed",
    ".hidden ghc_rust_async_exception_kill_other",
);

core::arch::global_asm!(
    r#"
    .text
    .macro mask_entry name, same_ret, set_interruptible
    .globl \name
    .type \name, @function
\name:
    leaq -8(%rbp), %r11
    cmpq %r15, %r11
    jb .L\name\()_gc
    movq {current_tso}(%r13), %r10
    movl {tso_flags}(%r10), %eax
    testl ${blockex}, %eax
    jnz .L\name\()_was_masked
    movq \same_ret@GOTPCREL(%rip), %r11
    cmpq %r11, (%rbp)
    jne .L\name\()_push_unmask
    addq $8, %rbp
    jmp .L\name\()_set_flags
.L\name\()_push_unmask:
    subq $8, %rbp
    movq stg_unmaskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r11
    movq %r11, (%rbp)
    jmp .L\name\()_set_flags
.L\name\()_was_masked:
    subq $8, %rbp
    testl ${interruptible}, %eax
    jnz .L\name\()_restore_interruptible
    movq stg_maskUninterruptiblezh_ret_info@GOTPCREL(%rip), %r11
    jmp .L\name\()_save_restore
.L\name\()_restore_interruptible:
    movq stg_maskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r11
.L\name\()_save_restore:
    movq %r11, (%rbp)
.L\name\()_set_flags:
    .if \set_interruptible
    orl ${both_bits}, {tso_flags}(%r10)
    .else
    orl ${blockex}, {tso_flags}(%r10)
    andl ${clear_interruptible}, {tso_flags}(%r10)
    .endif
    jmp stg_ap_v_fast@PLT
.L\name\()_gc:
    leaq \name(%rip), %r14
    jmp stg_gc_prim_p_ll@PLT
    .size \name, .-\name
    .endm

    mask_entry stg_maskAsyncExceptionszh, stg_maskAsyncExceptionszh_ret_info, 1
    mask_entry stg_maskUninterruptiblezh, stg_maskUninterruptiblezh_ret_info, 0

    .globl stg_unmaskAsyncExceptionszh
    .type stg_unmaskAsyncExceptionszh, @function
stg_unmaskAsyncExceptionszh:
    leaq -32(%rbp), %r11
    cmpq %r15, %r11
    jb .Lunmask_gc
    movq {current_tso}(%r13), %r10
    movl {tso_flags}(%r10), %eax
    testl ${blockex}, %eax
    jnz .Lunmask_was_masked
    subq $8, %rbp
    movq stg_unmaskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r11
    movq %r11, (%rbp)
    jmp .Lunmask_apply
.Lunmask_was_masked:
    movq stg_unmaskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r11
    cmpq %r11, (%rbp)
    jne .Lunmask_push_restore
    addq $8, %rbp
    jmp .Lunmask_clear_flags
.Lunmask_push_restore:
    subq $8, %rbp
    testl ${interruptible}, %eax
    jz .Lunmask_restore_uninterruptible
    movq stg_maskAsyncExceptionszh_ret_info@GOTPCREL(%rip), %r11
    jmp .Lunmask_save_restore
.Lunmask_restore_uninterruptible:
    movq stg_maskUninterruptiblezh_ret_info@GOTPCREL(%rip), %r11
.Lunmask_save_restore:
    movq %r11, (%rbp)
.Lunmask_clear_flags:
    andl ${clear_both}, {tso_flags}(%r10)
    movq {tso_blocked_exceptions}(%r10), %rax
    movq stg_END_TSO_QUEUE_closure@GOTPCREL(%rip), %r11
    cmpq %r11, %rax
    je .Lunmask_apply
    subq $24, %rbp
    movq stg_enter_info@GOTPCREL(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq stg_ap_v_info@GOTPCREL(%rip), %r11
    movq %r11, 16(%rbp)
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
    je .Lunmask_no_exception
    movq {current_tso}(%r13), %r11
    cmpw ${thread_killed}, {tso_what_next}(%r11)
    je .Lunmask_killed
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
.Lunmask_killed:
    jmp stg_threadFinished@PLT
.Lunmask_no_exception:
    addq $24, %rbp
.Lunmask_apply:
    jmp stg_ap_v_fast@PLT
.Lunmask_gc:
    leaq stg_unmaskAsyncExceptionszh(%rip), %r14
    jmp stg_gc_prim_p_ll@PLT
    .size stg_unmaskAsyncExceptionszh, .-stg_unmaskAsyncExceptionszh

    .globl stg_killThreadzh
    .type stg_killThreadzh, @function
stg_killThreadzh:
    leaq -24(%rbp), %r11
    cmpq %r15, %r11
    jb .Lkill_gc
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_async_exception_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Lkill_ready
    movq $0, {hp_alloc}(%r13)
    jmp .Lkill_gc
.Lkill_ready:
    movq {current_tso}(%r13), %r11
    cmpq %r11, %rbx
    je .Lkill_self
    movq %r13, %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call ghc_rust_async_exception_kill_other@PLT
    addq $8, %rsp
    testb %al, %al
    jne .Lkill_block
    jmp *(%rbp)
.Lkill_block:
    jmp stg_block_throwto@PLT
.Lkill_self:
    jmp stg_killMyself@PLT
.Lkill_gc:
    leaq stg_killThreadzh(%rip), %rsi
    jmp stg_gc_prim_pp@PLT
    .size stg_killThreadzh, .-stg_killThreadzh
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_flags = const TSO_FLAGS,
    tso_blocked_exceptions = const TSO_BLOCKED_EXCEPTIONS,
    tso_what_next = const TSO_WHAT_NEXT,
    hp_alloc = const REG_HP_ALLOC,
    cap_reg_offset = const CAP_REG_OFFSET,
    blockex = const TSO_BLOCKEX_VALUE,
    interruptible = const TSO_INTERRUPTIBLE_VALUE,
    both_bits = const (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE),
    clear_interruptible = const (!(TSO_INTERRUPTIBLE_VALUE as u32)),
    clear_both = const (!((TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32)),
    thread_killed = const THREAD_KILLED_VALUE,
    options(att_syntax)
);
