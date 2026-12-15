#![no_std]

include!(env!("STARTUP_LAYOUT_RS"));

// Note [Void apply entry]
// ~~~~~~~~~~~~~~~~~~~~~~~
// A fast call can enter a thunk or an indirection. Put the return frame on
// the STG stack before entry. The return frame applies the void argument to
// the resulting function. Keep R1 on the STG stack when a heap check fails.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_ap_v_fast
    .type stg_ap_v_fast, @function
stg_ap_v_fast:
    leaq -8(%rbp), %rax
    cmpq %r15, %rax
    jb .Lapply_v_stack_gc
    movq %rax, %rbp
    leaq .Lapply_v_entry(%rip), %rax
    movq %rax, (%rbp)
    jmp stg_ap_0_fast@PLT
.Lapply_v_stack_gc:
    movq %rax, %rbp
    leaq .Lapply_v_entry(%rip), %rax
    movq %rax, (%rbp)
    jmp __stg_gc_enter_1@PLT
    .size stg_ap_v_fast, .-stg_ap_v_fast

    .balign 8
    .quad 0
    .long 30
    .long 0
    .globl stg_ap_v_info
    .type stg_ap_v_info, @object
stg_ap_v_info:
.Lapply_v_entry:
.Lapply_v_again:
    movq %rbx, %rax
    andl $7, %eax
    cmpl $1, %eax
    je .Lapply_v_tagged_one
    movq %rbx, %rax
    andq $-8, %rax
    movq %rax, %rbx
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .Lapply_v_indirection
    cmpl $28, %edx
    je .Lapply_v_indirection
    cmpl $8, %edx
    jb .Lapply_v_check_other
    cmpl $14, %edx
    jbe .Lapply_v_function
    cmpl $64, %edx
    je .Lapply_v_function
.Lapply_v_check_other:
    cmpl $23, %edx
    je .Lapply_v_bco
    cmpl $25, %edx
    je .Lapply_v_pap
    cmpl $15, %edx
    jb .Lapply_v_check_ap
    cmpl $22, %edx
    jbe .Lapply_v_enter
.Lapply_v_check_ap:
    cmpl $24, %edx
    je .Lapply_v_enter
    cmpl $26, %edx
    je .Lapply_v_enter
    cmpl $38, %edx
    je .Lapply_v_enter
    cmpl $58, %edx
    je .Lapply_v_enter
    leaq .Lapply_v_bad(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2

.Lapply_v_tagged_one:
    leaq -1(%rbx), %rax
    movq (%rax), %rcx
    addq $8, %rbp
    jmp *%rcx
.Lapply_v_indirection:
    movq 8(%rax), %rbx
    jmp .Lapply_v_again
.Lapply_v_enter:
    leaq .Lapply_v_entry(%rip), %rdx
    movq %rdx, (%rbp)
    jmp *%rcx
.Lapply_v_function:
    movl -20(%rcx), %edx
    cmpl $1, %edx
    jne .Lapply_v_function_pap
    leaq 1(%rax), %rbx
    addq $8, %rbp
    jmp *%rcx
.Lapply_v_function_pap:
    cmpl $8, %edx
    jae .Lapply_v_build_pap
    leaq (%rax,%rdx), %rbx
    jmp .Lapply_v_build_pap
.Lapply_v_bco:
    movl 32(%rax), %edx
    cmpl $1, %edx
    jne .Lapply_v_build_pap
    addq $8, %rbp
    jmp stg_BCO_info@PLT
.Lapply_v_pap:
    movl 8(%rax), %edx
    cmpl $1, %edx
    jne .Lapply_v_copy_pap
    leaq .Lapply_v_entry(%rip), %r14
    addq $8, %rbp
    jmp stg_PAP_apply@PLT

.Lapply_v_build_pap:
    addq $24, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_v_heap_gc
    leaq -16(%r12), %r8
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r8)
    subl $1, %edx
    movl %edx, 8(%r8)
    movl $0, 12(%r8)
    movq %rbx, 16(%r8)
    movq %r8, %rbx
    addq $8, %rbp
    jmp *(%rbp)
.Lapply_v_heap_gc:
    movq $24, {hp_alloc}(%r13)
    leaq .Lapply_v_entry(%rip), %rcx
    movq %rcx, (%rbp)
    jmp __stg_gc_enter_1@PLT

.Lapply_v_copy_pap:
    movl 12(%rax), %r8d
    leaq 24(,%r8,8), %r9
    addq %r9, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_v_copy_heap_gc
    leaq 8(%r12), %r10
    subq %r9, %r10
    movq stg_PAP_info@GOTPCREL(%rip), %r11
    movq %r11, (%r10)
    subl $1, %edx
    movl %edx, 8(%r10)
    movl %r8d, 12(%r10)
    movq 16(%rax), %r11
    movq %r11, 16(%r10)
    leaq 24(%rax), %rsi
    leaq 24(%r10), %rdi
    movl %r8d, %ecx
    rep movsq
    movq %r10, %rbx
    addq $8, %rbp
    jmp *(%rbp)
.Lapply_v_copy_heap_gc:
    movq %r9, {hp_alloc}(%r13)
    leaq .Lapply_v_entry(%rip), %rcx
    movq %rcx, (%rbp)
    jmp __stg_gc_enter_1@PLT
    .size stg_ap_v_info, .-stg_ap_v_info

    .section .rodata
.Lapply_v_bad:
    .asciz "stg_ap_v_ret"
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    options(att_syntax)
);

// Note [Word and Long apply frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Pointer and non-pointer arguments share the entry code. Their return
// frames have different bitmaps, so the collector scans each frame correctly.
// L1 lives in the register table on x86-64. Copy it through R2 for the
// shared entry path, and restore L1 before entering a function.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_ap_n_fast
    .type stg_ap_n_fast, @function
stg_ap_n_fast:
    leaq .Lapply_n_entry(%rip), %r11
    jmp .Lapply_word_fast
    .size stg_ap_n_fast, .-stg_ap_n_fast

    .globl stg_ap_l_fast
    .type stg_ap_l_fast, @function
stg_ap_l_fast:
    movq {long_reg}(%r13), %r14
    leaq .Lapply_l_entry(%rip), %r11
    jmp .Lapply_word_fast
    .size stg_ap_l_fast, .-stg_ap_l_fast

    .globl stg_ap_p_fast
    .type stg_ap_p_fast, @function
stg_ap_p_fast:
    leaq .Lapply_p_entry(%rip), %r11
    jmp .Lapply_word_fast
    .size stg_ap_p_fast, .-stg_ap_p_fast

    .balign 8
    .quad 65
    .long 30
    .long 0
    .globl stg_ap_n_info
    .type stg_ap_n_info, @object
stg_ap_n_info:
.Lapply_n_entry:
    leaq .Lapply_n_entry(%rip), %r11
    jmp .Lapply_word_ret
    .size stg_ap_n_info, .-stg_ap_n_info

    .balign 8
    .quad 65
    .long 30
    .long 0
    .globl stg_ap_l_info
    .type stg_ap_l_info, @object
stg_ap_l_info:
.Lapply_l_entry:
    movq 8(%rbp), %rax
    movq %rax, {long_reg}(%r13)
    leaq .Lapply_l_entry(%rip), %r11
    jmp .Lapply_word_ret
    .size stg_ap_l_info, .-stg_ap_l_info

    .balign 8
    .quad 1
    .long 30
    .long 0
    .globl stg_ap_p_info
    .type stg_ap_p_info, @object
stg_ap_p_info:
.Lapply_p_entry:
    leaq .Lapply_p_entry(%rip), %r11
    jmp .Lapply_word_ret
    .size stg_ap_p_info, .-stg_ap_p_info

.Lapply_word_fast:
    leaq -16(%rbp), %rax
    cmpq %r15, %rax
    jb .Lapply_word_stack_gc
    movq %rax, %rbp
    movq %r11, (%rbp)
    movq %r14, 8(%rbp)
    jmp stg_ap_0_fast@PLT
.Lapply_word_stack_gc:
    movq %rax, %rbp
    movq %r11, (%rbp)
    movq %r14, 8(%rbp)
    jmp __stg_gc_enter_1@PLT

.Lapply_word_ret:
.Lapply_word_again:
    movq %rbx, %rax
    andl $7, %eax
    cmpl $1, %eax
    je .Lapply_word_tagged_one
    movq %rbx, %rax
    andq $-8, %rax
    movq %rax, %rbx
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .Lapply_word_indirection
    cmpl $28, %edx
    je .Lapply_word_indirection
    cmpl $8, %edx
    jb .Lapply_word_check_other
    cmpl $14, %edx
    jbe .Lapply_word_function
    cmpl $64, %edx
    je .Lapply_word_function
.Lapply_word_check_other:
    cmpl $23, %edx
    je .Lapply_word_bco
    cmpl $25, %edx
    je .Lapply_word_pap
    cmpl $15, %edx
    jb .Lapply_word_check_ap
    cmpl $22, %edx
    jbe .Lapply_word_enter
.Lapply_word_check_ap:
    cmpl $24, %edx
    je .Lapply_word_enter
    cmpl $26, %edx
    je .Lapply_word_enter
    cmpl $38, %edx
    je .Lapply_word_enter
    cmpl $58, %edx
    je .Lapply_word_enter
    leaq .Lapply_word_bad(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2

.Lapply_word_tagged_one:
    leaq -1(%rbx), %rax
    movq (%rax), %rcx
    movq 8(%rbp), %r14
    addq $16, %rbp
    jmp *%rcx
.Lapply_word_indirection:
    movq 8(%rax), %rbx
    jmp .Lapply_word_again
.Lapply_word_enter:
    movq %r11, (%rbp)
    jmp *%rcx
.Lapply_word_function:
    movl -20(%rcx), %edx
    cmpl $1, %edx
    jne .Lapply_word_function_pap
    movq 8(%rbp), %r14
    leaq 1(%rax), %rbx
    addq $16, %rbp
    jmp *%rcx
.Lapply_word_function_pap:
    cmpl $8, %edx
    jae .Lapply_word_build_pap
    leaq (%rax,%rdx), %rbx
    jmp .Lapply_word_build_pap
.Lapply_word_bco:
    movl 32(%rax), %edx
    cmpl $1, %edx
    jne .Lapply_word_build_pap
    addq $8, %rbp
    jmp stg_BCO_info@PLT
.Lapply_word_pap:
    movl 8(%rax), %edx
    cmpl $1, %edx
    jne .Lapply_word_copy_pap
    movq %r11, %r14
    addq $8, %rbp
    jmp stg_PAP_apply@PLT

.Lapply_word_build_pap:
    addq $32, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_word_heap_gc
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
.Lapply_word_heap_gc:
    movq $32, {hp_alloc}(%r13)
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT

.Lapply_word_copy_pap:
    movl 12(%rax), %r8d
    leaq 32(,%r8,8), %r9
    addq %r9, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_word_copy_heap_gc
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
.Lapply_word_copy_heap_gc:
    movq %r9, {hp_alloc}(%r13)
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT

    .section .rodata
.Lapply_word_bad:
    .asciz "stg_ap_n_or_p_ret"
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    long_reg = const REG_L1,
    options(att_syntax)
);
