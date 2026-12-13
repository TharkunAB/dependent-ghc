#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("MVAR_BLOCK_LAYOUT_RS"));

// Note [Native MVar block return frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Each block entry keeps its MVar lock while the scheduler saves the TSO.
// Its final action releases the lock. The return frame restarts the primop
// if the thread wakes without completing the queued operation.
core::arch::global_asm!(
    r#"
    .text
    .macro block_one name, primop
    .balign 8
    .quad 1
    .long {ret_small_type}
    .long 0
    .globl \name\()_info
    .type \name\()_info, @function
\name\()_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp \primop@PLT
    .size \name\()_info, .-\name\()_info

    .globl \name\()_finally
    .type \name\()_finally, @function
\name\()_finally:
    movq stg_MVAR_DIRTY_info@GOTPCREL(%rip), %r11
    movq %r11, (%rsi)
    jmp StgReturn@PLT
    .size \name\()_finally, .-\name\()_finally

    .globl \name
    .type \name, @function
\name:
    subq $16, %rbp
    leaq \name\()_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %rbx, %rsi
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    leaq \name\()_finally(%rip), %r14
    jmp stg_returnToSchedButFirst@PLT
    .size \name, .-\name
    .endm

    block_one stg_block_takemvar, stg_takeMVarzh
    block_one stg_block_readmvar, stg_readMVarzh

    .balign 8
    .quad 2
    .long {ret_small_type}
    .long 0
    .globl stg_block_putmvar_info
    .type stg_block_putmvar_info, @function
stg_block_putmvar_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp stg_putMVarzh@PLT
    .size stg_block_putmvar_info, .-stg_block_putmvar_info

    .globl stg_block_putmvar_finally
    .type stg_block_putmvar_finally, @function
stg_block_putmvar_finally:
    movq stg_MVAR_DIRTY_info@GOTPCREL(%rip), %r11
    movq %r11, (%rsi)
    jmp StgReturn@PLT
    .size stg_block_putmvar_finally, .-stg_block_putmvar_finally

    .globl stg_block_putmvar
    .type stg_block_putmvar, @function
stg_block_putmvar:
    subq $24, %rbp
    leaq stg_block_putmvar_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rbx, %rsi
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    leaq stg_block_putmvar_finally(%rip), %r14
    jmp stg_returnToSchedButFirst@PLT
    .size stg_block_putmvar, .-stg_block_putmvar
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_what_next = const TSO_WHAT_NEXT,
    reg_ret = const REG_RET,
    thread_run_ghc = const THREAD_RUN_GHC_VALUE,
    thread_blocked = const THREAD_BLOCKED_VALUE,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
