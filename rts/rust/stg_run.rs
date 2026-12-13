// Note [Native STG entry]
// ~~~~~~~~~~~~~~~~~~~~~~~
// STG uses r13 for BaseReg and rbx for R1 on x86-64.
// Save the C callee-saved registers before the jump to STG.
// Keep rsp at 64n - 8 at each STG entry for vector calls.
// Keep the stack and unwind layout in sync with StgStartup.cmm.
core::arch::global_asm!(
    r#"
    .globl StgRun
    .hidden StgRun
    .type StgRun, @function
StgRun:
    .cfi_startproc
    movq %rsp, %r11
    subq $56, %rsp
    andq $-64, %rsp
    movq %rsp, %rax
    subq $16392, %rsp
    movq %rbx, 0(%rax)
    movq %rbp, 8(%rax)
    movq %r12, 16(%rax)
    movq %r13, 24(%rax)
    movq %r14, 32(%rax)
    movq %r15, 40(%rax)
    movq %r11, 48(%rax)

    .cfi_def_cfa rsp, 0
    .cfi_offset rbx, 16392
    .cfi_offset rbp, 16400
    .cfi_offset r12, 16408
    .cfi_offset r13, 16416
    .cfi_offset r14, 16424
    .cfi_offset r15, 16432
    # The original rsp is at *(rsp + 16440).
    # DW_CFA_val_expression sets the caller rsp to that value plus eight.
    .cfi_escape 0x16, 0x07, 0x07, 0x77, 0xb8, 0x80, 0x01, 0x06, 0x38, 0x22
    # DW_CFA_expression finds the return address at the original rsp.
    .cfi_escape 0x10, 0x10, 0x05, 0x77, 0xb8, 0x80, 0x01, 0x06

    movq %rsi, %r13
    movq %rdi, %rax
    .globl StgRunJmp
    .hidden StgRunJmp
    .type StgRunJmp, @function
StgRunJmp:
    jmp *%rax

    .globl StgReturn
    .type StgReturn, @function
StgReturn:
    movq %rbx, %rax
    addq $16392, %rsp
    movq 0(%rsp), %rbx
    movq 8(%rsp), %rbp
    movq 16(%rsp), %r12
    movq 24(%rsp), %r13
    movq 32(%rsp), %r14
    movq 40(%rsp), %r15
    movq 48(%rsp), %rsp
    retq
    .cfi_endproc
    .size StgRun, .-StgRun
"#,
    options(att_syntax)
);
