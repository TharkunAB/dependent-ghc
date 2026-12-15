#![no_std]

// Float and Double arguments arrive in XMM1. The native STG return
// convention uses R1..R4 for these unboxed tuples.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_decodeFloatzuIntzh
    .type stg_decodeFloatzuIntzh, @function
stg_decodeFloatzuIntzh:
    subq $24, %rsp
    leaq 0(%rsp), %rdi
    leaq 8(%rsp), %rsi
    movss %xmm1, %xmm0
    call ghc_rust_decode_float_int@PLT
    movq 0(%rsp), %rbx
    movq 8(%rsp), %r14
    addq $24, %rsp
    jmp *(%rbp)
    .size stg_decodeFloatzuIntzh, .-stg_decodeFloatzuIntzh

    .globl stg_decodeDoublezu2Intzh
    .type stg_decodeDoublezu2Intzh, @function
stg_decodeDoublezu2Intzh:
    subq $40, %rsp
    movq $0, 0(%rsp)
    leaq 0(%rsp), %rdi
    leaq 8(%rsp), %rsi
    leaq 16(%rsp), %rdx
    leaq 24(%rsp), %rcx
    movsd %xmm1, %xmm0
    call ghc_rust_decode_double_2int@PLT
    movq 0(%rsp), %rbx
    movq 8(%rsp), %r14
    movq 16(%rsp), %rsi
    movq 24(%rsp), %rdi
    addq $40, %rsp
    jmp *(%rbp)
    .size stg_decodeDoublezu2Intzh, .-stg_decodeDoublezu2Intzh

    .globl stg_decodeDoublezuInt64zh
    .type stg_decodeDoublezuInt64zh, @function
stg_decodeDoublezuInt64zh:
    subq $24, %rsp
    leaq 0(%rsp), %rdi
    movsd %xmm1, %xmm0
    call ghc_rust_decode_double_int64@PLT
    movq 0(%rsp), %rbx
    movq %rax, %r14
    addq $24, %rsp
    jmp *(%rbp)
    .size stg_decodeDoublezuInt64zh, .-stg_decodeDoublezuInt64zh
"#,
    options(att_syntax)
);

// Stable pointer handles use the Rust table's index-plus-one representation.
// The helpers provide the table lock and acquire loads.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_makeStablePtrzh
    .type stg_makeStablePtrzh, @function
stg_makeStablePtrzh:
    subq $8, %rsp
    movq %rbx, %rdi
    call getStablePtr@PLT
    movq %rax, %rbx
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_makeStablePtrzh, .-stg_makeStablePtrzh

    .globl stg_deRefStablePtrzh
    .type stg_deRefStablePtrzh, @function
stg_deRefStablePtrzh:
    subq $8, %rsp
    movq %rbx, %rdi
    call deRefStablePtr@PLT
    movq %rax, %rbx
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_deRefStablePtrzh, .-stg_deRefStablePtrzh
"#,
    options(att_syntax)
);

// Bdescr maps a heap pointer to a 64-byte descriptor in its megablock.
// The native block flags occupy two bytes at descriptor offset 46.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_isByteArrayPinnedzh
    .type stg_isByteArrayPinnedzh, @function
stg_isByteArrayPinnedzh:
    movq %rbx, %rax
    andq $0xff000, %rax
    shrq $6, %rax
    movq %rbx, %rcx
    andq $-1048576, %rcx
    orq %rcx, %rax
    movzwl 46(%rax), %eax
    testl $4, %eax
    setne %al
    movzbl %al, %ebx
    jmp *(%rbp)
    .size stg_isByteArrayPinnedzh, .-stg_isByteArrayPinnedzh

    .globl stg_isMutableByteArrayPinnedzh
    .type stg_isMutableByteArrayPinnedzh, @function
stg_isMutableByteArrayPinnedzh:
    jmp stg_isByteArrayPinnedzh
    .size stg_isMutableByteArrayPinnedzh, .-stg_isMutableByteArrayPinnedzh

    .globl stg_isByteArrayWeaklyPinnedzh
    .type stg_isByteArrayWeaklyPinnedzh, @function
stg_isByteArrayWeaklyPinnedzh:
    movq %rbx, %rax
    andq $0xff000, %rax
    shrq $6, %rax
    movq %rbx, %rcx
    andq $-1048576, %rcx
    orq %rcx, %rax
    movzwl 46(%rax), %eax
    testl $518, %eax
    setne %al
    movzbl %al, %ebx
    jmp *(%rbp)
    .size stg_isByteArrayWeaklyPinnedzh, .-stg_isByteArrayWeaklyPinnedzh

    .globl stg_isMutableByteArrayWeaklyPinnedzh
    .type stg_isMutableByteArrayWeaklyPinnedzh, @function
stg_isMutableByteArrayWeaklyPinnedzh:
    jmp stg_isByteArrayWeaklyPinnedzh
    .size stg_isMutableByteArrayWeaklyPinnedzh, .-stg_isMutableByteArrayWeaklyPinnedzh
"#,
    options(att_syntax)
);
