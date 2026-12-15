#![no_std]

// Note [Native stack apply entries]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The function argument type selects one entry in stg_ap_stack_entries.
// Each entry loads the STG argument registers from Sp. Pointer calls with
// more than five arguments leave the remaining arguments on the stack.

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro APPLY_WORDS suffix, count
    .globl stg_ap_stk_\suffix
    .type stg_ap_stk_\suffix, @function
stg_ap_stk_\suffix:
    .if \count >= 5
    movq 32(%rbp), %r9
    .endif
    .if \count >= 4
    movq 24(%rbp), %r8
    .endif
    .if \count >= 3
    movq 16(%rbp), %rdi
    .endif
    .if \count >= 2
    movq 8(%rbp), %rsi
    .endif
    .if \count >= 1
    movq 0(%rbp), %r14
    .endif
    addq $(\count * 8), %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_\suffix, .-stg_ap_stk_\suffix
    .endm

    .globl stg_ap_stk_
    .type stg_ap_stk_, @function
stg_ap_stk_:
    jmp .Lstack_apply_enter
    .size stg_ap_stk_, .-stg_ap_stk_

    APPLY_WORDS n, 1
    APPLY_WORDS p, 1
    APPLY_WORDS nn, 2
    APPLY_WORDS np, 2
    APPLY_WORDS pn, 2
    APPLY_WORDS pp, 2
    APPLY_WORDS nnn, 3
    APPLY_WORDS nnp, 3
    APPLY_WORDS npn, 3
    APPLY_WORDS npp, 3
    APPLY_WORDS pnn, 3
    APPLY_WORDS pnp, 3
    APPLY_WORDS ppn, 3
    APPLY_WORDS ppp, 3
    APPLY_WORDS pppp, 4
    APPLY_WORDS ppppp, 5
    APPLY_WORDS pppppp, 5
    APPLY_WORDS ppppppp, 5
    APPLY_WORDS pppppppp, 5

    .globl stg_ap_stk_f
    .type stg_ap_stk_f, @function
stg_ap_stk_f:
    movss 0(%rbp), %xmm1
    addq $8, %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_f, .-stg_ap_stk_f

    .globl stg_ap_stk_d
    .type stg_ap_stk_d, @function
stg_ap_stk_d:
    movsd 0(%rbp), %xmm1
    addq $8, %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_d, .-stg_ap_stk_d

    .globl stg_ap_stk_l
    .type stg_ap_stk_l, @function
stg_ap_stk_l:
    jmp .Lstack_apply_enter
    .size stg_ap_stk_l, .-stg_ap_stk_l

    .globl stg_ap_stk_v16
    .type stg_ap_stk_v16, @function
stg_ap_stk_v16:
    movdqu 0(%rbp), %xmm1
    addq $16, %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_v16, .-stg_ap_stk_v16

    .globl stg_ap_stk_v32
    .type stg_ap_stk_v32, @function
stg_ap_stk_v32:
    vmovdqu 0(%rbp), %ymm1
    addq $32, %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_v32, .-stg_ap_stk_v32

    .globl stg_ap_stk_v64
    .type stg_ap_stk_v64, @function
stg_ap_stk_v64:
    vmovdqu64 0(%rbp), %zmm1
    addq $64, %rbp
    jmp .Lstack_apply_enter
    .size stg_ap_stk_v64, .-stg_ap_stk_v64

.Lstack_apply_enter:
    movq %rbx, %rax
    andq $-8, %rax
    jmp *(%rax)

    .section .data.rel.ro
    .balign 8
    .globl stg_ap_stack_entries
    .type stg_ap_stack_entries, @object
stg_ap_stack_entries:
    .quad 0, 0, 0
    .quad stg_ap_stk_
    .quad stg_ap_stk_n
    .quad stg_ap_stk_p
    .quad stg_ap_stk_f
    .quad stg_ap_stk_d
    .quad stg_ap_stk_l
    .quad stg_ap_stk_v16
    .quad stg_ap_stk_v32
    .quad stg_ap_stk_v64
    .quad stg_ap_stk_nn
    .quad stg_ap_stk_np
    .quad stg_ap_stk_pn
    .quad stg_ap_stk_pp
    .quad stg_ap_stk_nnn
    .quad stg_ap_stk_nnp
    .quad stg_ap_stk_npn
    .quad stg_ap_stk_npp
    .quad stg_ap_stk_pnn
    .quad stg_ap_stk_pnp
    .quad stg_ap_stk_ppn
    .quad stg_ap_stk_ppp
    .quad stg_ap_stk_pppp
    .quad stg_ap_stk_ppppp
    .quad stg_ap_stk_pppppp
    .quad stg_ap_stk_ppppppp
    .quad stg_ap_stk_pppppppp
    .size stg_ap_stack_entries, .-stg_ap_stack_entries
"#,
    options(att_syntax)
);
