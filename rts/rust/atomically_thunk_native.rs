#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("ATOMICALLY_THUNK_LAYOUT_RS"));

// Note [Native atomically thunk]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// An interrupted transaction can leave an atomically thunk in an AP_STACK.
// Entering that thunk starts the transaction again with its saved code.
// stg_atomicallyzh owns the transaction and its stack frame.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 1
    .long {thunk_type}
    .long 0
    .globl stg_atomically_info
    .type stg_atomically_info, @function
stg_atomically_info:
    movq {thunk_code}(%rbx), %rbx
    jmp stg_atomicallyzh@PLT
    .size stg_atomically_info, .-stg_atomically_info
"#,
    thunk_type = const THUNK_TYPE,
    thunk_code = const THUNK_CODE,
    options(att_syntax)
);
