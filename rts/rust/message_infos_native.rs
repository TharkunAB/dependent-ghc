#![no_std]
#![cfg(not(ghc_rts_profiling))]

// These messages contain data. Entering one is an RTS error.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 4
    .long 50
    .long 0
    .globl stg_MSG_THROWTO_info
    .type stg_MSG_THROWTO_info, @function
stg_MSG_THROWTO_info:
    subq $8, %rsp
    leaq .Lentered_throwto(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_THROWTO_info, .-stg_MSG_THROWTO_info

    .balign 8
    .quad 3
    .long 50
    .long 0
    .globl stg_MSG_CLONE_STACK_info
    .type stg_MSG_CLONE_STACK_info, @function
stg_MSG_CLONE_STACK_info:
    subq $8, %rsp
    leaq .Lentered_clone_stack(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_CLONE_STACK_info, .-stg_MSG_CLONE_STACK_info

    .balign 8
    .long 2
    .long 2
    .long 50
    .long 0
    .globl stg_MSG_UPD_TSO_FLAG_info
    .type stg_MSG_UPD_TSO_FLAG_info, @function
stg_MSG_UPD_TSO_FLAG_info:
    subq $8, %rsp
    leaq .Lentered_upd_tso_flag(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_UPD_TSO_FLAG_info, .-stg_MSG_UPD_TSO_FLAG_info

    .section .rodata
.Lentered_throwto:
    .asciz "MSG_THROWTO object (%p) entered!"
.Lentered_clone_stack:
    .asciz "stg_MSG_CLONE_STACK object (%p) entered!"
.Lentered_upd_tso_flag:
    .asciz "stg_MSG_UPD_TSO_FLAG object (%p) entered!"
"#,
    options(att_syntax)
);
