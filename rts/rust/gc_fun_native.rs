#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("GC_FUN_NATIVE_LAYOUT_RS"));

const _: () = assert!(TAG_MASK_VALUE == 7 && ARG_GEN_VALUE == 0 && ARG_BCO_VALUE == 2);

// Note [Native function GC frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The heap-check path can reach this entry with live FP or vector argument
// registers. Read only integer registers before dispatch. A specialized save
// entry writes each argument to the STG stack before it calls stg_gc_noregs.
// The RET_FUN frame stores the argument count for GC stack walking. Its return
// entry loads arguments through the matching stack-apply entry.

core::arch::global_asm!(
    r#"
    .text
    .globl __stg_gc_fun
    .type __stg_gc_fun, @function
__stg_gc_fun:
    movq %rbx, %rax
    andq $-8, %rax
    movq (%rax), %rcx
    movslq -{fun_type_back}(%rcx), %rax
    cmpq ${arg_gen}, %rax
    je .Lgc_fun_generic
    cmpq ${arg_gen_big}, %rax
    je .Lgc_fun_generic_big
    movq stg_stack_save_entries@GOTPCREL(%rip), %r11
    jmp *(%r11,%rax,8)
.Lgc_fun_generic:
    movq -{fun_bitmap_back}(%rcx), %rax
    andq ${bitmap_size_mask}, %rax
    jmp .Lgc_fun_generic_save
.Lgc_fun_generic_big:
    movslq -{fun_bitmap_back}(%rcx), %rax
    addq %rcx, %rax
    movq (%rax), %rax
.Lgc_fun_generic_save:
    subq $24, %rbp
    leaq stg_gc_fun_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rax, 8(%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size __stg_gc_fun, .-__stg_gc_fun

    .balign 8
    .quad 0
    .long {ret_fun_type}
    .long 0
    .globl stg_gc_fun_info
    .type stg_gc_fun_info, @function
stg_gc_fun_info:
    movq 16(%rbp), %rbx
    addq $24, %rbp
    movq %rbx, %rax
    andq $-8, %rax
    movq (%rax), %rcx
    movslq -{fun_type_back}(%rcx), %rax
    cmpq ${arg_gen}, %rax
    je .Lgc_fun_slow_apply
    cmpq ${arg_gen_big}, %rax
    je .Lgc_fun_slow_apply
    cmpq ${arg_bco}, %rax
    je .Lgc_fun_bco
    movq stg_ap_stack_entries@GOTPCREL(%rip), %r11
    jmp *(%r11,%rax,8)
.Lgc_fun_slow_apply:
    movslq -{fun_slow_apply_back}(%rcx), %rax
    addq %rcx, %rax
    jmp *%rax
.Lgc_fun_bco:
    subq $16, %rbp
    leaq stg_apply_interp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT
    .size stg_gc_fun_info, .-stg_gc_fun_info

    .macro SAVE_WORDS name, regs, size
    .globl stg_stk_save_\name
    .type stg_stk_save_\name, @function
stg_stk_save_\name:
    subq $((3 + \regs) * 8), %rbp
    .if \regs >= 5
    movq %r9, 56(%rbp)
    .endif
    .if \regs >= 4
    movq %r8, 48(%rbp)
    .endif
    .if \regs >= 3
    movq %rdi, 40(%rbp)
    .endif
    .if \regs >= 2
    movq %rsi, 32(%rbp)
    .endif
    .if \regs >= 1
    movq %r14, 24(%rbp)
    .endif
    leaq stg_gc_fun_info(%rip), %rax
    movq %rax, (%rbp)
    movq $\size, 8(%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_stk_save_\name, .-stg_stk_save_\name
    .endm

    .globl stg_stk_save_
    .type stg_stk_save_, @function
stg_stk_save_:
    subq $24, %rbp
    leaq stg_gc_fun_info(%rip), %rax
    movq %rax, (%rbp)
    movq $0, 8(%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_stk_save_, .-stg_stk_save_

    SAVE_WORDS n, 1, 1
    SAVE_WORDS p, 1, 1
    SAVE_WORDS nn, 2, 2
    SAVE_WORDS np, 2, 2
    SAVE_WORDS pn, 2, 2
    SAVE_WORDS pp, 2, 2
    SAVE_WORDS nnn, 3, 3
    SAVE_WORDS nnp, 3, 3
    SAVE_WORDS npn, 3, 3
    SAVE_WORDS npp, 3, 3
    SAVE_WORDS pnn, 3, 3
    SAVE_WORDS pnp, 3, 3
    SAVE_WORDS ppn, 3, 3
    SAVE_WORDS ppp, 3, 3
    SAVE_WORDS pppp, 4, 4
    SAVE_WORDS ppppp, 5, 5
    SAVE_WORDS pppppp, 5, 6
    SAVE_WORDS ppppppp, 5, 7
    SAVE_WORDS pppppppp, 5, 8

    .globl stg_stk_save_f
    .type stg_stk_save_f, @function
stg_stk_save_f:
    subq $32, %rbp
    movss %xmm1, 24(%rbp)
    jmp .Lgc_fun_save_scalar
    .size stg_stk_save_f, .-stg_stk_save_f

    .globl stg_stk_save_d
    .type stg_stk_save_d, @function
stg_stk_save_d:
    subq $32, %rbp
    movsd %xmm1, 24(%rbp)
.Lgc_fun_save_scalar:
    leaq stg_gc_fun_info(%rip), %rax
    movq %rax, (%rbp)
    movq $1, 8(%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_stk_save_d, .-stg_stk_save_d

    .globl stg_stk_save_l
    .type stg_stk_save_l, @function
stg_stk_save_l:
    subq $24, %rbp
    leaq stg_gc_fun_info(%rip), %rax
    movq %rax, (%rbp)
    movq $1, 8(%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_stk_save_l, .-stg_stk_save_l

    .globl stg_stk_save_v16
    .type stg_stk_save_v16, @function
stg_stk_save_v16:
    subq $40, %rbp
    movdqu %xmm1, 24(%rbp)
    movq $2, 8(%rbp)
    jmp .Lgc_fun_save_vector
    .size stg_stk_save_v16, .-stg_stk_save_v16

    .globl stg_stk_save_v32
    .type stg_stk_save_v32, @function
stg_stk_save_v32:
    subq $56, %rbp
    vmovdqu %ymm1, 24(%rbp)
    movq $4, 8(%rbp)
    jmp .Lgc_fun_save_vector
    .size stg_stk_save_v32, .-stg_stk_save_v32

    .globl stg_stk_save_v64
    .type stg_stk_save_v64, @function
stg_stk_save_v64:
    subq $88, %rbp
    vmovdqu64 %zmm1, 24(%rbp)
    movq $8, 8(%rbp)
.Lgc_fun_save_vector:
    leaq stg_gc_fun_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_stk_save_v64, .-stg_stk_save_v64

    .section .data.rel.ro
    .balign 8
    .globl stg_stack_save_entries
    .type stg_stack_save_entries, @object
stg_stack_save_entries:
    .quad 0, 0, 0
    .quad stg_stk_save_
    .quad stg_stk_save_n
    .quad stg_stk_save_p
    .quad stg_stk_save_f
    .quad stg_stk_save_d
    .quad stg_stk_save_l
    .quad stg_stk_save_v16
    .quad stg_stk_save_v32
    .quad stg_stk_save_v64
    .quad stg_stk_save_nn
    .quad stg_stk_save_np
    .quad stg_stk_save_pn
    .quad stg_stk_save_pp
    .quad stg_stk_save_nnn
    .quad stg_stk_save_nnp
    .quad stg_stk_save_npn
    .quad stg_stk_save_npp
    .quad stg_stk_save_pnn
    .quad stg_stk_save_pnp
    .quad stg_stk_save_ppn
    .quad stg_stk_save_ppp
    .quad stg_stk_save_pppp
    .quad stg_stk_save_ppppp
    .quad stg_stk_save_pppppp
    .quad stg_stk_save_ppppppp
    .quad stg_stk_save_pppppppp
    .size stg_stack_save_entries, .-stg_stack_save_entries
"#,
    fun_type_back = const FUN_TYPE_BACK,
    fun_bitmap_back = const FUN_BITMAP_BACK,
    fun_slow_apply_back = const FUN_SLOW_APPLY_BACK,
    bitmap_size_mask = const BITMAP_SIZE_MASK_VALUE,
    arg_gen = const ARG_GEN_VALUE,
    arg_gen_big = const ARG_GEN_BIG_VALUE,
    arg_bco = const ARG_BCO_VALUE,
    ret_fun_type = const RET_FUN_TYPE,
    options(att_syntax)
);
