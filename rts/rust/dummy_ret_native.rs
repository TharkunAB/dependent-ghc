#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("DUMMY_RET_LAYOUT_RS"));

const _: () = assert!(INFO_TABLE_BYTES == 16);
const _: () = assert!(CON_INFO_TABLE_BYTES == 24);
const _: () = assert!(CLOSURE_BYTES == 8);

// The static closure enters a zero-argument constructor return.
core::arch::global_asm!(
    r#"
    .section .rodata
.Ldummy_ret_description:
    .asciz "DUMMY_RET"
    .text
    .balign 8
    .quad .Ldummy_ret_description - stg_dummy_ret_info
    .quad 0
    .long {constr_nocaf_type}
    .long 0
    .globl stg_dummy_ret_info
    .type stg_dummy_ret_info, @object
stg_dummy_ret_info:
    jmp *(%rbp)
    .size stg_dummy_ret_info, .-stg_dummy_ret_info

    .data
    .balign 8
    .globl stg_dummy_ret_closure
    .type stg_dummy_ret_closure, @object
stg_dummy_ret_closure:
    .quad stg_dummy_ret_info
    .size stg_dummy_ret_closure, .-stg_dummy_ret_closure
"#,
    constr_nocaf_type = const CONSTR_NOCAF_TYPE,
    options(att_syntax)
);
