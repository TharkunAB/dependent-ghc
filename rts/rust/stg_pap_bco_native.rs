#![no_std]

// Note [Native PAP and BCO entries]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A PAP stores its function at byte 16 and its arguments at byte 24 in the
// nonprofiling RTS. The apply entry copies those arguments to the STG stack.
// It then uses the function's argument type to select a stack apply entry.
// The BCO fun_type field is 24 bytes before its entry. The BCO entry leaves
// an interpreter frame on the STG stack.

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long 25
    .long 0
    .globl stg_PAP_info
    .type stg_PAP_info, @function
stg_PAP_info:
    subq $8, %rsp
    leaq .Lpap_entered(%rip), %rdi
    movq %rbx, %rsi
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_PAP_info, .-stg_PAP_info

    .globl stg_PAP_apply
    .type stg_PAP_apply, @function
stg_PAP_apply:
    movslq 12(%rbx), %r11
    leaq (,%r11,8), %rax
    leaq -16(%rbp), %rdx
    subq %rax, %rdx
    cmpq %r15, %rdx
    jb .Lpap_stack_gc
    movq %rbx, %r10
    subq %rax, %rbp
    movq %r11, %rcx
    leaq 24(%r10), %rsi
    movq %rbp, %rdi
    rep movsq
    movq 16(%r10), %rbx
    movq %rbx, %rax
    andq $-8, %rax
    movq (%rax), %rax
    leaq -40(%rax), %r10
    movslq 16(%r10), %rcx
    cmpq $2, %rcx
    je .Lpap_bco
    cmpq $1, %rcx
    jbe .Lpap_slow
    movq stg_ap_stack_entries@GOTPCREL(%rip), %rax
    jmp *(%rax,%rcx,8)
.Lpap_slow:
    movslq (%r10), %rax
    leaq 40(%r10,%rax), %rax
    jmp *%rax
.Lpap_bco:
    subq $16, %rbp
    leaq stg_apply_interp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT
.Lpap_stack_gc:
    subq $8, %rbp
    movq %r14, (%rbp)
    jmp stg_gc_unpt_r1@PLT
    .size stg_PAP_apply, .-stg_PAP_apply

    .balign 8
    .quad 0
    .long 29
    .long 0
    .globl stg_apply_interp_info
    .type stg_apply_interp_info, @function
stg_apply_interp_info:
    jmp stg_yield_to_interpreter@PLT
    .size stg_apply_interp_info, .-stg_apply_interp_info

    .balign 8
    .quad 2
    .quad 3
    .long 23
    .long 0
    .globl stg_BCO_info
    .type stg_BCO_info, @function
stg_BCO_info:
    subq $16, %rbp
    leaq stg_apply_interp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT
    .size stg_BCO_info, .-stg_BCO_info

    .section .rodata
.Lpap_entered:
    .asciz "PAP object (%p) entered!"
"#,
    options(att_syntax)
);
