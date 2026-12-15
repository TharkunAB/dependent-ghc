#![no_std]

use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("EXCEPTION_ENTRY_LAYOUT_RS"));

// Note [Native catch and exception entries]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The catch frame keeps its handler in one pointer word. The stack-check
// frame keeps both the IO action and handler as pointers across GC.
// Arithmetic wrappers use ghc_hs_iface after Haskell registers it.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_masking_state(base: *const u8) -> usize {
    let tso = unsafe { base.add(REG_CURRENT_TSO).cast::<*mut u8>().read() };
    let flags = unsafe { AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()).load(Ordering::Relaxed) };
    ((flags & TSO_BLOCKEX_BIT as u32 != 0) as usize)
        + ((flags & TSO_INTERRUPTIBLE_BIT as u32 != 0) as usize)
}

core::arch::global_asm!(".hidden ghc_rust_get_masking_state");

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_raiseIOzh
    .type stg_raiseIOzh, @function
stg_raiseIOzh:
    jmp stg_raisezh@PLT
    .size stg_raiseIOzh, .-stg_raiseIOzh

    .macro arithmetic_raise name, field
    .globl \name
    .type \name, @function
\name:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq \field(%r11), %rbx
    jmp stg_raisezh@PLT
    .size \name, .-\name
    .endm

    arithmetic_raise stg_raiseDivZZerozh, {iface_div_zero}
    arithmetic_raise stg_raiseUnderflowzh, {iface_underflow}
    arithmetic_raise stg_raiseOverflowzh, {iface_overflow}

    .globl stg_paniczh
    .type stg_paniczh, @function
stg_paniczh:
    movq %rbx, %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2
    .size stg_paniczh, .-stg_paniczh

    .section .rodata
.Labsent_error_format:
    .asciz "Oops!  Entered absent arg %s"
    .text
    .globl stg_absentErrorzh
    .type stg_absentErrorzh, @function
stg_absentErrorzh:
    leaq .Labsent_error_format(%rip), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    xorl %eax, %eax
    call ssbarf@PLT
    ud2
    .size stg_absentErrorzh, .-stg_absentErrorzh

    .globl stg_getMaskingStatezh
    .type stg_getMaskingStatezh, @function
stg_getMaskingStatezh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_get_masking_state@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_getMaskingStatezh, .-stg_getMaskingStatezh

    .balign 8
    .quad 1
    .long {catch_frame_type}
    .long 0
    .globl stg_catch_frame_info
    .type stg_catch_frame_info, @object
stg_catch_frame_info:
    addq $16, %rbp
    jmp *(%rbp)
    .size stg_catch_frame_info, .-stg_catch_frame_info

    .globl stg_catchzh
    .type stg_catchzh, @function
stg_catchzh:
    leaq -16(%rbp), %rax
    cmpq %r15, %rax
    jb .Lcatch_stack_gc
    movq %rax, %rbp
    leaq stg_catch_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %r14, 8(%rbp)
    jmp stg_ap_v_fast@PLT
.Lcatch_stack_gc:
    subq $32, %rbp
    leaq .Lcatch_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_catchzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_catchzh, .-stg_catchzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lcatch_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11
"#,
    iface_div_zero = const IFACE_DIV_ZERO,
    iface_underflow = const IFACE_UNDERFLOW,
    iface_overflow = const IFACE_OVERFLOW,
    catch_frame_type = const CATCH_FRAME_TYPE,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
