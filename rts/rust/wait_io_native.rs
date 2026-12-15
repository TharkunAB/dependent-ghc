#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("WAIT_IO_NATIVE_LAYOUT_RS"));

// Note [Native readiness wait frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The I/O manager writes outcome and result into the blocked frame. A return
// frame raises an I/O exception only for a reported failure. The scheduler
// receives ThreadBlocked after the entry writes ThreadRunGHC to the TSO.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_waitReadzh
    .type stg_waitReadzh, @function
stg_waitReadzh:
    xorl %edx, %edx
    jmp .Lwait_io_submit
    .size stg_waitReadzh, .-stg_waitReadzh

    .globl stg_waitWritezh
    .type stg_waitWritezh, @function
stg_waitWritezh:
    movl $1, %edx
    jmp .Lwait_io_submit
    .size stg_waitWritezh, .-stg_waitWritezh

.Lwait_io_submit:
    movq %rbx, %rcx
    movq {current_tso}(%r13), %rsi
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {cap_iomgr}(%rdi), %rdi
    subq $8, %rsp
    call syncIOWaitReady@PLT
    addq $8, %rsp
    testl %eax, %eax
    je stg_block_io_unit
    cmpl $1, %eax
    je .Lwait_io_success
    jl .Lwait_io_failure
    cmpl $2, %eax
    je .Lwait_io_heap_overflow
    jmp .Lwait_io_bad_result

.Lwait_io_success:
    jmp *(%rbp)
.Lwait_io_failure:
    movslq %eax, %r14
    negq %r14
    xorq %rbx, %rbx
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {raise_prim_io}(%r11), %r11
    jmp *%r11
.Lwait_io_heap_overflow:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {heap_overflow}(%r11), %rbx
    jmp stg_raisezh@PLT
.Lwait_io_bad_result:
    leaq .Lwait_io_bad_result_text(%rip), %rdi
    subq $8, %rsp
    call sbarf@PLT

    .globl stg_block_io_unit
    .type stg_block_io_unit, @function
stg_block_io_unit:
    leaq stg_block_io_unit_info(%rip), %r11
    jmp .Lwait_io_block
    .size stg_block_io_unit, .-stg_block_io_unit

    .globl stg_block_io_int
    .type stg_block_io_int, @function
stg_block_io_int:
    leaq stg_block_io_int_info(%rip), %r11
    jmp .Lwait_io_block
    .size stg_block_io_int, .-stg_block_io_int

.Lwait_io_block:
    subq $24, %rbp
    movq %r11, (%rbp)
    movq $0, 8(%rbp)
    movq $0, 16(%rbp)
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSched@PLT

    .balign 8
    .quad {io_bitmap}
    .long {ret_small_type}
    .long 0
    .globl stg_block_io_unit_info
    .type stg_block_io_unit_info, @function
stg_block_io_unit_info:
    cmpq $2, 8(%rbp)
    je .Lwait_io_frame_failure
    addq $24, %rbp
    jmp *(%rbp)
    .size stg_block_io_unit_info, .-stg_block_io_unit_info

    .balign 8
    .quad {io_bitmap}
    .long {ret_small_type}
    .long 0
    .globl stg_block_io_int_info
    .type stg_block_io_int_info, @function
stg_block_io_int_info:
    cmpq $2, 8(%rbp)
    je .Lwait_io_frame_failure
    movq 16(%rbp), %rbx
    addq $24, %rbp
    jmp *(%rbp)
    .size stg_block_io_int_info, .-stg_block_io_int_info

.Lwait_io_frame_failure:
    movq 16(%rbp), %r14
    addq $24, %rbp
    xorq %rbx, %rbx
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {raise_prim_io}(%r11), %r11
    jmp *%r11

    .section .rodata
.Lwait_io_bad_result_text:
    .asciz "syncIOWaitReady result encoding error"
"#,
    current_tso = const REG_CURRENT_TSO,
    cap_reg_offset = const CAP_REG_OFFSET,
    cap_iomgr = const CAP_IOMGR,
    raise_prim_io = const IFACE_RAISE_PRIM_IO,
    heap_overflow = const IFACE_HEAP_OVERFLOW,
    tso_what_next = const TSO_WHAT_NEXT,
    reg_ret = const REG_RET,
    thread_run_ghc = const THREAD_RUN_GHC_VALUE,
    thread_blocked = const THREAD_BLOCKED_VALUE,
    io_bitmap = const IO_FRAME_BITMAP,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
