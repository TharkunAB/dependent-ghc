#![no_std]

include!(env!("STARTUP_LAYOUT_RS"));

// Note [Scalar apply frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~
// A Float or Double argument occupies one nonpointer word on the STG stack.
// The return frame keeps that word live while a thunk is evaluated. The
// return entry loads XMM1 before it enters a function of arity one.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro APPLY_SCALAR name, move
    .globl \name\()_fast
    .type \name\()_fast, @function
\name\()_fast:
    leaq -16(%rbp), %rax
    cmpq %r15, %rax
    jb .L\name\()_stack_gc
    movq %rax, %rbp
    leaq \name\()_info(%rip), %rax
    movq %rax, (%rbp)
    \move %xmm1, 8(%rbp)
    jmp stg_ap_0_fast@PLT
.L\name\()_stack_gc:
    movq %rax, %rbp
    leaq \name\()_info(%rip), %rax
    movq %rax, (%rbp)
    \move %xmm1, 8(%rbp)
    jmp __stg_gc_enter_1@PLT
    .size \name\()_fast, .-\name\()_fast

    .balign 8
    .quad 65
    .long 30
    .long 0
    .globl \name\()_info
    .type \name\()_info, @object
\name\()_info:
.L\name\()_again:
    movq %rbx, %rax
    andl $7, %eax
    cmpl $1, %eax
    je .L\name\()_tagged_one
    movq %rbx, %rax
    andq $-8, %rax
    movq %rax, %rbx
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .L\name\()_indirection
    cmpl $28, %edx
    je .L\name\()_indirection
    cmpl $8, %edx
    jb .L\name\()_check_other
    cmpl $14, %edx
    jbe .L\name\()_function
    cmpl $64, %edx
    je .L\name\()_function
.L\name\()_check_other:
    cmpl $23, %edx
    je .L\name\()_bco
    cmpl $25, %edx
    je .L\name\()_pap
    cmpl $15, %edx
    jb .L\name\()_check_ap
    cmpl $22, %edx
    jbe .L\name\()_enter
.L\name\()_check_ap:
    cmpl $24, %edx
    je .L\name\()_enter
    cmpl $26, %edx
    je .L\name\()_enter
    cmpl $38, %edx
    je .L\name\()_enter
    cmpl $58, %edx
    je .L\name\()_enter
    leaq .L\name\()_bad(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2

.L\name\()_tagged_one:
    leaq -1(%rbx), %rax
    movq (%rax), %rcx
    \move 8(%rbp), %xmm1
    addq $16, %rbp
    jmp *%rcx
.L\name\()_indirection:
    movq 8(%rax), %rbx
    jmp .L\name\()_again
.L\name\()_enter:
    leaq \name\()_info(%rip), %rdx
    movq %rdx, (%rbp)
    jmp *%rcx
.L\name\()_function:
    movl -20(%rcx), %edx
    cmpl $1, %edx
    jne .L\name\()_function_pap
    \move 8(%rbp), %xmm1
    leaq 1(%rax), %rbx
    addq $16, %rbp
    jmp *%rcx
.L\name\()_function_pap:
    cmpl $8, %edx
    jae .L\name\()_build_pap
    leaq (%rax,%rdx), %rbx
    jmp .L\name\()_build_pap
.L\name\()_bco:
    movl 32(%rax), %edx
    cmpl $1, %edx
    jne .L\name\()_build_pap
    addq $8, %rbp
    jmp stg_BCO_info@PLT
.L\name\()_pap:
    movl 8(%rax), %edx
    cmpl $1, %edx
    jne .L\name\()_copy_pap
    leaq \name\()_info(%rip), %r14
    addq $8, %rbp
    jmp stg_PAP_apply@PLT

.L\name\()_build_pap:
    addq $32, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .L\name\()_heap_gc
    leaq -24(%r12), %r8
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r8)
    subl $1, %edx
    movl %edx, 8(%r8)
    movl $1, 12(%r8)
    movq %rbx, 16(%r8)
    movq 8(%rbp), %r9
    movq %r9, 24(%r8)
    movq %r8, %rbx
    addq $16, %rbp
    jmp *(%rbp)
.L\name\()_heap_gc:
    movq $32, {hp_alloc}(%r13)
    leaq \name\()_info(%rip), %r11
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT

.L\name\()_copy_pap:
    movl 12(%rax), %r8d
    leaq 32(,%r8,8), %r9
    addq %r9, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .L\name\()_copy_heap_gc
    leaq 8(%r12), %r10
    subq %r9, %r10
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r10)
    subl $1, %edx
    movl %edx, 8(%r10)
    leal 1(%r8), %ecx
    movl %ecx, 12(%r10)
    movq 16(%rax), %r9
    movq %r9, 16(%r10)
    leaq 24(%rax), %rsi
    leaq 24(%r10), %rdi
    movl %r8d, %ecx
    rep movsq
    movq 8(%rbp), %r9
    movq %r9, (%rdi)
    movq %r10, %rbx
    addq $16, %rbp
    jmp *(%rbp)
.L\name\()_copy_heap_gc:
    movq %r9, {hp_alloc}(%r13)
    leaq \name\()_info(%rip), %r11
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT
    .size \name\()_info, .-\name\()_info
    .endm

    APPLY_SCALAR stg_ap_f, movss
    APPLY_SCALAR stg_ap_d, movsd

    .section .rodata
.Lstg_ap_f_bad:
    .asciz "stg_ap_f_ret"
.Lstg_ap_d_bad:
    .asciz "stg_ap_d_ret"
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    options(att_syntax)
);
