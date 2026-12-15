#![no_std]

include!(env!("CTOI_NATIVE_LAYOUT_RS"));

// Note [Native interpreted returns]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Scalar return entries save one STG register above a return frame. The void
// entry pushes only the return frame. Each entry then yields to the interpreter.
// L1 lives in the register table on x86-64.
//
// A native tuple return uses the STG registers and stack. The generic frame
// reads its spill count from the TSO and restores the previous count. The
// small frames encode counts zero through eight in their entry points.
// Register bits and push order match PUSH_SCALAR_ARG_REGS on x86-64.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro ctoi_info name
    .balign 8
    .quad 0
    .long {ret_bco}
    .long 0
    .globl \name
    .type \name, @function
\name:
    .endm

    ctoi_info stg_ctoi_R1p_info
    subq $16, %rbp
    leaq stg_ret_p_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_R1n_info
    subq $16, %rbp
    leaq stg_ret_n_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_F1_info
    subq $16, %rbp
    leaq stg_ret_f_info(%rip), %rax
    movq %rax, (%rbp)
    movss %xmm1, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_D1_info
    subq $16, %rbp
    leaq stg_ret_d_info(%rip), %rax
    movq %rax, (%rbp)
    movsd %xmm1, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_L1_info
    subq $16, %rbp
    leaq stg_ret_l_info(%rip), %rax
    movq %rax, (%rbp)
    movq {long_reg}(%r13), %rax
    movq %rax, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_V_info
    subq $8, %rbp
    leaq stg_ret_v_info(%rip), %rax
    movq %rax, (%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ctoi_t_info
    movq {current_tso}(%r13), %rax
    movq {spill}(%rax), %rax
    leaq (%rbp,%rax,8), %rbp
    movq 32(%rbp), %rcx
    movq {current_tso}(%r13), %rdx
    movq %rcx, {spill}(%rdx)
    movq 16(%rbp), %rcx
    movq 24(%rbp), %rdx
    negq %rax
    leaq (%rbp,%rax,8), %rbp
    jmp .Lctoi_push

    ctoi_info stg_ctoi_t0_info
    xorl %eax, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t1_info
    movl $1, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t2_info
    movl $2, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t3_info
    movl $3, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t4_info
    movl $4, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t5_info
    movl $5, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t6_info
    movl $6, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t7_info
    movl $7, %eax
    jmp .Lctoi_small
    ctoi_info stg_ctoi_t8_info
    movl $8, %eax
.Lctoi_small:
    leaq (%rbp,%rax,8), %rbp
    movq 16(%rbp), %rcx
    movq 24(%rbp), %rdx
    negq %rax
    leaq (%rbp,%rax,8), %rbp

.Lctoi_push:
    testq $0x800, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm6, (%rbp)
1:  testq $0x400, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm5, (%rbp)
1:  testq $0x200, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm4, (%rbp)
1:  testq $0x100, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm3, (%rbp)
1:  testq $0x80, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm2, (%rbp)
1:  testq $0x40, %rcx
    jz 1f
    subq $8, %rbp
    movsd %xmm1, (%rbp)
1:  testq $0x20, %rcx
    jz 1f
    subq $8, %rbp
    movq %r9, (%rbp)
1:  testq $0x10, %rcx
    jz 1f
    subq $8, %rbp
    movq %r8, (%rbp)
1:  testq $0x08, %rcx
    jz 1f
    subq $8, %rbp
    movq %rdi, (%rbp)
1:  testq $0x04, %rcx
    jz 1f
    subq $8, %rbp
    movq %rsi, (%rbp)
1:  testq $0x02, %rcx
    jz 1f
    subq $8, %rbp
    movq %r14, (%rbp)
1:  testq $0x01, %rcx
    jz 1f
    subq $8, %rbp
    movq %rbx, (%rbp)
1:  subq $24, %rbp
    leaq stg_ret_t_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rdx, 8(%rbp)
    movq %rcx, 16(%rbp)
    jmp stg_yield_to_interpreter@PLT

    ctoi_info stg_ret_t_info
    movq 16(%rbp), %rax
    addq $24, %rbp
    movq %rax, %rcx
    shrq $24, %rcx
    testb $0x01, %al
    jz 1f
    movq (%rbp), %rbx
    addq $8, %rbp
1:  testb $0x02, %al
    jz 1f
    movq (%rbp), %r14
    addq $8, %rbp
1:  testb $0x04, %al
    jz 1f
    movq (%rbp), %rsi
    addq $8, %rbp
1:  testb $0x08, %al
    jz 1f
    movq (%rbp), %rdi
    addq $8, %rbp
1:  testb $0x10, %al
    jz 1f
    movq (%rbp), %r8
    addq $8, %rbp
1:  testb $0x20, %al
    jz 1f
    movq (%rbp), %r9
    addq $8, %rbp
1:  testb $0x40, %al
    jz 1f
    movsd (%rbp), %xmm1
    addq $8, %rbp
1:  testq $0x80, %rax
    jz 1f
    movsd (%rbp), %xmm2
    addq $8, %rbp
1:  testq $0x100, %rax
    jz 1f
    movsd (%rbp), %xmm3
    addq $8, %rbp
1:  testq $0x200, %rax
    jz 1f
    movsd (%rbp), %xmm4
    addq $8, %rbp
1:  testq $0x400, %rax
    jz 1f
    movsd (%rbp), %xmm5
    addq $8, %rbp
1:  testq $0x800, %rax
    jz 1f
    movsd (%rbp), %xmm6
    addq $8, %rbp
1:  jmp *(%rbp,%rcx,8)
"#,
    current_tso = const REG_CURRENT_TSO,
    long_reg = const REG_L1,
    spill = const TSO_TUPLE_SPILL,
    ret_bco = const RET_BCO_TYPE,
    options(att_syntax)
);
