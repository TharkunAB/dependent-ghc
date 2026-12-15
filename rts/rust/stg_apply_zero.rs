// Enter a closure in R1, or return an evaluated closure to the stack frame.
// The native STG convention uses rbx for R1 and rbp for Sp.
// The info table type is eight bytes before its entry code pointer.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_ap_0_fast
    .type stg_ap_0_fast, @function
stg_ap_0_fast:
    movq %rbx, %rax
.Lapply_zero_again:
    testq $7, %rax
    jne .Lapply_zero_return
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .Lapply_zero_indirection
    cmpl $28, %edx
    je .Lapply_zero_indirection
    cmpl $8, %edx
    jb .Lapply_zero_enter
    cmpl $14, %edx
    jbe .Lapply_zero_return
    cmpl $23, %edx
    je .Lapply_zero_return
    cmpl $25, %edx
    je .Lapply_zero_return
    cmpl $64, %edx
    je .Lapply_zero_return
.Lapply_zero_enter:
    movq %rax, %rbx
    jmp *%rcx
.Lapply_zero_indirection:
    movq 8(%rax), %rax
    jmp .Lapply_zero_again
.Lapply_zero_return:
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_ap_0_fast, .-stg_ap_0_fast
"#,
    options(att_syntax)
);
