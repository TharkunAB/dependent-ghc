#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("GC_PRIM_LAYOUT_RS"));

// Note [Primitive GC restart frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Save pointer arguments on the STG stack before a collection. The final
// frame word is an entry address, not a heap pointer. The return info table
// restores the STG registers and jumps to that entry after GC updates roots.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_gc_prim_p_ll
    .type stg_gc_prim_p_ll, @function
stg_gc_prim_p_ll:
    subq $24, %rbp
    leaq stg_gc_prim_p_ll_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_gc_prim_p_ll, .-stg_gc_prim_p_ll

    .balign 8
    .quad {p_bitmap}
    .long {ret_small_type}
    .long 0
    .globl stg_gc_prim_p_ll_info
    .type stg_gc_prim_p_ll_info, @object
stg_gc_prim_p_ll_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11
    .size stg_gc_prim_p_ll_info, .-stg_gc_prim_p_ll_info

    .globl stg_gc_prim_pp
    .type stg_gc_prim_pp, @function
stg_gc_prim_pp:
    .globl stg_gc_prim_pp_ll
    .type stg_gc_prim_pp_ll, @function
stg_gc_prim_pp_ll:
    subq $32, %rbp
    leaq stg_gc_prim_pp_ll_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_gc_prim_pp_ll, .-stg_gc_prim_pp_ll
    .size stg_gc_prim_pp, .-stg_gc_prim_pp

    .balign 8
    .quad {pp_bitmap}
    .long {ret_small_type}
    .long 0
    .globl stg_gc_prim_pp_ll_info
    .type stg_gc_prim_pp_ll_info, @object
stg_gc_prim_pp_ll_info:
    movq 24(%rbp), %r11
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq $32, %rbp
    jmp *%r11
    .size stg_gc_prim_pp_ll_info, .-stg_gc_prim_pp_ll_info
"#,
    p_bitmap = const P_BITMAP,
    pp_bitmap = const PP_BITMAP,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
