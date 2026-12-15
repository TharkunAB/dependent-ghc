#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("MISC_PRIMOPS_LAYOUT_RS"));

// Note [Native noDuplicate restart]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// noDuplicate leaves a return frame before threadPaused. If the pause
// suspends this computation, the saved frame runs noDuplicate again when
// the computation resumes. The current frame is removed only if it remains
// on top of the live stack after threadPaused returns.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long {ret_small_type}
    .long 0
    .globl stg_noDuplicate_info
    .type stg_noDuplicate_info, @function
stg_noDuplicate_info:
    addq $8, %rbp
    jmp stg_noDuplicatezh
    .size stg_noDuplicate_info, .-stg_noDuplicate_info

    .globl stg_noDuplicatezh
    .type stg_noDuplicatezh, @function
stg_noDuplicatezh:
    movq n_capabilities@GOTPCREL(%rip), %r11
    cmpl $1, (%r11)
    je .Lmisc_nodup_return
    .if {ticky_enabled}
    movq STK_CHK_ctr@GOTPCREL(%rip), %r11
    incq (%r11)
    .endif
    leaq -8(%rbp), %rax
    cmpq %r15, %rax
    jb .Lmisc_nodup_gc
    movq %rax, %rbp
    leaq stg_noDuplicate_info(%rip), %r11
    movq %r11, (%rbp)
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp
    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    subq $8, %rsp
    call threadPaused@PLT
    addq $8, %rsp
    movq {current_tso}(%r13), %r11
    cmpw ${thread_killed}, {tso_what_next}(%r11)
    je .Lmisc_nodup_killed
    movq %r13, %rdi
    subq $40, %rsp
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq (%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    addq $40, %rsp
    leaq stg_noDuplicate_info(%rip), %r11
    cmpq %r11, (%rbp)
    jne .Lmisc_nodup_return
    addq $8, %rbp
.Lmisc_nodup_return:
    jmp *(%rbp)
.Lmisc_nodup_gc:
    leaq stg_noDuplicatezh(%rip), %rbx
    jmp stg_gc_prim@PLT
.Lmisc_nodup_killed:
    jmp stg_threadFinished@PLT
    .size stg_noDuplicatezh, .-stg_noDuplicatezh

    .balign 8
    .quad 1
    .long {ann_frame_type}
    .long 0
    .globl stg_ann_frame_info
    .type stg_ann_frame_info, @function
stg_ann_frame_info:
    addq ${ann_frame_bytes}, %rbp
    jmp *(%rbp)
    .size stg_ann_frame_info, .-stg_ann_frame_info

    .globl stg_annotateStackzh
    .type stg_annotateStackzh, @function
stg_annotateStackzh:
    leaq -{frame_check_bytes}(%rbp), %rax
    cmpq %r15, %rax
    jb .Lmisc_ann_gc
    subq ${ann_frame_bytes}, %rbp
    leaq stg_ann_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, {ann_ann}(%rbp)
    movq %r14, %rbx
    jmp stg_ap_v_fast@PLT
.Lmisc_ann_gc:
    subq ${gc_frame_bytes}, %rbp
    leaq .Lmisc_ann_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_annotateStackzh, .-stg_annotateStackzh

    .balign 8
    .quad 2
    .long {ret_small_type}
    .long 0
.Lmisc_ann_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq ${gc_frame_bytes}, %rbp
    jmp stg_annotateStackzh

    .balign 8
    .quad 1
    .long {ret_small_type}
    .long 0
    .globl stg_keepAlive_frame_info
    .type stg_keepAlive_frame_info, @function
stg_keepAlive_frame_info:
    addq ${keep_alive_frame_bytes}, %rbp
    jmp *(%rbp)
    .size stg_keepAlive_frame_info, .-stg_keepAlive_frame_info

    .globl stg_keepAlivezh
    .type stg_keepAlivezh, @function
stg_keepAlivezh:
    leaq -{frame_check_bytes}(%rbp), %rax
    cmpq %r15, %rax
    jb .Lmisc_keep_alive_gc
    subq ${keep_alive_frame_bytes}, %rbp
    leaq stg_keepAlive_frame_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, {keep_alive_c}(%rbp)
    movq %r14, %rbx
    jmp stg_ap_v_fast@PLT
.Lmisc_keep_alive_gc:
    subq ${gc_frame_bytes}, %rbp
    leaq .Lmisc_keep_alive_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_keepAlivezh, .-stg_keepAlivezh

    .balign 8
    .quad 2
    .long {ret_small_type}
    .long 0
.Lmisc_keep_alive_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq ${gc_frame_bytes}, %rbp
    jmp stg_keepAlivezh

    .globl stg_clearCCSzh
    .type stg_clearCCSzh, @function
stg_clearCCSzh:
    jmp stg_ap_v_fast@PLT
    .size stg_clearCCSzh, .-stg_clearCCSzh
"#,
    current_tso = const REG_CURRENT_TSO,
    tso_what_next = const TSO_WHAT_NEXT,
    cap_reg_offset = const CAP_REG_OFFSET,
    ann_ann = const ANN_ANN,
    keep_alive_c = const KEEP_ALIVE_C,
    ann_frame_bytes = const ANN_FRAME_BYTES,
    keep_alive_frame_bytes = const KEEP_ALIVE_FRAME_BYTES,
    frame_check_bytes = const FRAME_CHECK_BYTES,
    gc_frame_bytes = const GC_FRAME_BYTES,
    ret_small_type = const RET_SMALL_TYPE,
    ann_frame_type = const ANN_FRAME_TYPE,
    thread_killed = const THREAD_KILLED_VALUE,
    ticky_enabled = const TICKY_ENABLED,
    options(att_syntax)
);
