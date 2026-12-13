#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("DEAD_SLOT_LAYOUT_RS"));

const _: () = assert!(INFO_TABLE_BYTES == 16);
const _: () = assert!(CON_INFO_TABLE_BYTES == 24);
const _: () = assert!(CLOSURE_BYTES == 8);

// The constructor description is one word before the standard info table.
// The static closure holds the entry address of that table.
core::arch::global_asm!(
    r#"
    .section .rodata
.Ldead_slot_description:
    .asciz "DEAD_SLOT"
.Ldead_slot_message:
    .asciz "DEAD_SLOT object (%p) entered!"
    .text
    .balign 8
    .quad .Ldead_slot_description - stg_DEAD_SLOT_info
    .quad 0
    .long {constr_nocaf_type}
    .long 0
    .globl stg_DEAD_SLOT_info
    .type stg_DEAD_SLOT_info, @object
stg_DEAD_SLOT_info:
    leaq .Ldead_slot_message(%rip), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_DEAD_SLOT_info, .-stg_DEAD_SLOT_info

    .data
    .balign 8
    .globl stg_DEAD_SLOT_closure
    .type stg_DEAD_SLOT_closure, @object
stg_DEAD_SLOT_closure:
    .quad stg_DEAD_SLOT_info
    .size stg_DEAD_SLOT_closure, .-stg_DEAD_SLOT_closure
"#,
    constr_nocaf_type = const CONSTR_NOCAF_TYPE,
    options(att_syntax)
);
