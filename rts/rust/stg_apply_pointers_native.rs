#![no_std]

include!(env!("STARTUP_LAYOUT_RS"));

// Note [Two-pointer apply]
// ~~~~~~~~~~~~~~~~~~~~~~~~
// The return frame holds the two pointers while a thunk is evaluated. A
// function of arity one leaves a one-pointer apply frame for the next call.
// A function of greater arity stores both pointers in a PAP.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_ap_pp_fast
    .type stg_ap_pp_fast, @function
stg_ap_pp_fast:
    leaq -24(%rbp), %rax
    cmpq %r15, %rax
    jb .Lapply_pp_stack_gc
    movq %rax, %rbp
    leaq stg_ap_pp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %r14, 8(%rbp)
    movq %rsi, 16(%rbp)
    jmp stg_ap_0_fast@PLT
.Lapply_pp_stack_gc:
    movq %rax, %rbp
    leaq stg_ap_pp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %r14, 8(%rbp)
    movq %rsi, 16(%rbp)
    jmp __stg_gc_enter_1@PLT
    .size stg_ap_pp_fast, .-stg_ap_pp_fast

    .balign 8
    .quad 2
    .long 30
    .long 0
    .globl stg_ap_pp_info
    .type stg_ap_pp_info, @object
stg_ap_pp_info:
.Lapply_pp_again:
    movq %rbx, %rax
    andl $7, %eax
    cmpl $2, %eax
    je .Lapply_pp_tagged_two
    movq %rbx, %rax
    andq $-8, %rax
    movq %rax, %rbx
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .Lapply_pp_indirection
    cmpl $28, %edx
    je .Lapply_pp_indirection
    cmpl $8, %edx
    jb .Lapply_pp_check_other
    cmpl $14, %edx
    jbe .Lapply_pp_function
    cmpl $64, %edx
    je .Lapply_pp_function
.Lapply_pp_check_other:
    cmpl $23, %edx
    je .Lapply_pp_bco
    cmpl $25, %edx
    je .Lapply_pp_pap
    cmpl $15, %edx
    jb .Lapply_pp_check_ap
    cmpl $22, %edx
    jbe .Lapply_pp_enter
.Lapply_pp_check_ap:
    cmpl $24, %edx
    je .Lapply_pp_enter
    cmpl $26, %edx
    je .Lapply_pp_enter
    cmpl $38, %edx
    je .Lapply_pp_enter
    cmpl $58, %edx
    je .Lapply_pp_enter
    leaq .Lapply_pp_bad(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2

.Lapply_pp_tagged_two:
    leaq -2(%rbx), %rax
    movq (%rax), %rcx
    movq 8(%rbp), %r14
    movq 16(%rbp), %rsi
    addq $24, %rbp
    jmp *%rcx
.Lapply_pp_indirection:
    movq 8(%rax), %rbx
    jmp .Lapply_pp_again
.Lapply_pp_enter:
    leaq stg_ap_pp_info(%rip), %rdx
    movq %rdx, (%rbp)
    jmp *%rcx
.Lapply_pp_function:
    movl -20(%rcx), %edx
    cmpl $1, %edx
    je .Lapply_pp_function_one
    cmpl $2, %edx
    je .Lapply_pp_function_two
    cmpl $8, %edx
    jae .Lapply_pp_build_pap
    leaq (%rax,%rdx), %rbx
    jmp .Lapply_pp_build_pap
.Lapply_pp_function_one:
    movq 8(%rbp), %r14
    leaq stg_ap_p_info(%rip), %r8
    movq %r8, 8(%rbp)
    addq $8, %rbp
    leaq 1(%rax), %rbx
    jmp *%rcx
.Lapply_pp_function_two:
    movq 8(%rbp), %r14
    movq 16(%rbp), %rsi
    addq $24, %rbp
    leaq 2(%rax), %rbx
    jmp *%rcx
.Lapply_pp_bco:
    movl 32(%rax), %edx
    cmpl $1, %edx
    je .Lapply_pp_bco_one
    cmpl $2, %edx
    je .Lapply_pp_bco_two
    jmp .Lapply_pp_build_pap
.Lapply_pp_bco_one:
    movq 8(%rbp), %r8
    movq %r8, (%rbp)
    leaq stg_ap_p_info(%rip), %r8
    movq %r8, 8(%rbp)
    jmp stg_BCO_info@PLT
.Lapply_pp_bco_two:
    addq $8, %rbp
    jmp stg_BCO_info@PLT
.Lapply_pp_pap:
    movl 8(%rax), %edx
    cmpl $1, %edx
    je .Lapply_pp_pap_one
    cmpl $2, %edx
    je .Lapply_pp_pap_two
    jmp .Lapply_pp_copy_pap
.Lapply_pp_pap_one:
    movq 8(%rbp), %r8
    movq %r8, (%rbp)
    leaq stg_ap_p_info(%rip), %r14
    movq %r14, 8(%rbp)
    jmp stg_PAP_apply@PLT
.Lapply_pp_pap_two:
    addq $8, %rbp
    leaq stg_ap_pp_info(%rip), %r14
    jmp stg_PAP_apply@PLT

.Lapply_pp_build_pap:
    addq $40, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_pp_heap_gc
    leaq -32(%r12), %r8
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r8)
    subl $2, %edx
    movl %edx, 8(%r8)
    movl $2, 12(%r8)
    movq %rbx, 16(%r8)
    movq 8(%rbp), %r9
    movq %r9, 24(%r8)
    movq 16(%rbp), %r9
    movq %r9, 32(%r8)
    movq %r8, %rbx
    addq $24, %rbp
    jmp *(%rbp)
.Lapply_pp_heap_gc:
    movq $40, {hp_alloc}(%r13)
    leaq stg_ap_pp_info(%rip), %r11
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT

.Lapply_pp_copy_pap:
    movl 12(%rax), %r8d
    leaq 40(,%r8,8), %r9
    addq %r9, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lapply_pp_copy_heap_gc
    leaq 8(%r12), %r10
    subq %r9, %r10
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r10)
    subl $2, %edx
    movl %edx, 8(%r10)
    leal 2(%r8), %ecx
    movl %ecx, 12(%r10)
    movq 16(%rax), %r9
    movq %r9, 16(%r10)
    leaq 24(%rax), %rsi
    leaq 24(%r10), %rdi
    movl %r8d, %ecx
    rep movsq
    movq 8(%rbp), %r9
    movq %r9, (%rdi)
    movq 16(%rbp), %r9
    movq %r9, 8(%rdi)
    movq %r10, %rbx
    addq $24, %rbp
    jmp *(%rbp)
.Lapply_pp_copy_heap_gc:
    movq %r9, {hp_alloc}(%r13)
    leaq stg_ap_pp_info(%rip), %r11
    movq %r11, (%rbp)
    jmp __stg_gc_enter_1@PLT
    .size stg_ap_pp_info, .-stg_ap_pp_info

    .section .rodata
.Lapply_pp_bad:
    .asciz "stg_ap_pp_ret"
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    options(att_syntax)
);

// Note [Pointer apply dispatch]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// These entries save register arguments in a return frame. The shared
// dispatch splits the frame when a function consumes fewer arguments. A
// six-pointer call leaves its sixth argument on the stack, as the native
// calling convention has five pointer argument registers.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro APPLY_PTR name, nwords, total, frame_bytes
    .globl \name\()_fast
    .type \name\()_fast, @function
\name\()_fast:
    leaq -\frame_bytes(%rbp), %rax
    cmpq %r15, %rax
    jb .L\name\()_stack_gc
    movq %rax, %rbp
    leaq \name\()_info(%rip), %rax
    movq %rax, (%rbp)
    .if \nwords >= 1
    movq %r14, 8(%rbp)
    .endif
    .if \nwords >= 2
    movq %rsi, 16(%rbp)
    .endif
    .if \nwords >= 3
    movq %rdi, 24(%rbp)
    .endif
    .if \nwords >= 4
    movq %r8, 32(%rbp)
    .endif
    .if \nwords >= 5
    movq %r9, 40(%rbp)
    .endif
    jmp stg_ap_0_fast@PLT
.L\name\()_stack_gc:
    movq %rax, %rbp
    leaq \name\()_info(%rip), %rax
    movq %rax, (%rbp)
    .if \nwords >= 1
    movq %r14, 8(%rbp)
    .endif
    .if \nwords >= 2
    movq %rsi, 16(%rbp)
    .endif
    .if \nwords >= 3
    movq %rdi, 24(%rbp)
    .endif
    .if \nwords >= 4
    movq %r8, 32(%rbp)
    .endif
    .if \nwords >= 5
    movq %r9, 40(%rbp)
    .endif
    jmp __stg_gc_enter_1@PLT
    .size \name\()_fast, .-\name\()_fast

    .balign 8
    .quad \nwords
    .long 30
    .long 0
    .globl \name\()_info
    .type \name\()_info, @object
\name\()_info:
    movl $\nwords, %r10d
    movl $\total, %r11d
    jmp .Lptr_again
    .size \name\()_info, .-\name\()_info
    .endm

    APPLY_PTR stg_ap_pv, 1, 2, 16
    APPLY_PTR stg_ap_ppv, 2, 3, 24
    APPLY_PTR stg_ap_ppp, 3, 3, 32
    APPLY_PTR stg_ap_pppv, 3, 4, 32
    APPLY_PTR stg_ap_pppp, 4, 4, 40
    APPLY_PTR stg_ap_ppppp, 5, 5, 48
    APPLY_PTR stg_ap_pppppp, 6, 6, 48

.Lptr_again:
    movq %rbx, %rax
    andl $7, %eax
    cmpl %r11d, %eax
    je .Lptr_tagged_exact
    movq %rbx, %rax
    andq $-8, %rax
    movq %rax, %rbx
    movq (%rax), %rcx
    movzwl -8(%rcx), %edx
    cmpl $27, %edx
    je .Lptr_indirection
    cmpl $28, %edx
    je .Lptr_indirection
    cmpl $8, %edx
    jb .Lptr_check_other
    cmpl $14, %edx
    jbe .Lptr_function
    cmpl $64, %edx
    je .Lptr_function
.Lptr_check_other:
    cmpl $23, %edx
    je .Lptr_bco
    cmpl $25, %edx
    je .Lptr_pap
    cmpl $15, %edx
    jb .Lptr_check_ap
    cmpl $22, %edx
    jbe .Lptr_enter
.Lptr_check_ap:
    cmpl $24, %edx
    je .Lptr_enter
    cmpl $26, %edx
    je .Lptr_enter
    cmpl $38, %edx
    je .Lptr_enter
    cmpl $58, %edx
    je .Lptr_enter
    leaq .Lptr_bad(%rip), %rdi
    subq $8, %rsp
    xorl %eax, %eax
    call sbarf@PLT
    ud2

.Lptr_tagged_exact:
    movq %rbx, %rax
    subq %r11, %rax
    movq (%rax), %rcx
    movl %r11d, %edx
    jmp .Lptr_function_exact
.Lptr_indirection:
    movq 8(%rax), %rbx
    jmp .Lptr_again
.Lptr_enter:
    jmp *%rcx
.Lptr_function:
    movl -20(%rcx), %edx
    cmpl %r11d, %edx
    ja .Lptr_function_pap
    leaq (%rax,%rdx), %rbx
    cmpl %r11d, %edx
    je .Lptr_function_exact
    jmp .Lptr_function_partial
.Lptr_function_pap:
    cmpl $8, %edx
    jae .Lptr_build_pap
    leaq (%rax,%rdx), %rbx
    jmp .Lptr_build_pap
.Lptr_function_exact:
    movq %rcx, %rax
    jmp .Lptr_load_args
.Lptr_function_partial:
    movq %rcx, %rax
    jmp .Lptr_load_args

.Lptr_load_args:
    cmpl $1, %edx
    jb .Lptr_args_loaded
    movq 8(%rbp), %r14
    cmpl $2, %edx
    jb .Lptr_args_loaded
    cmpl $2, %r10d
    jb .Lptr_args_loaded
    movq 16(%rbp), %rsi
    cmpl $3, %edx
    jb .Lptr_args_loaded
    cmpl $3, %r10d
    jb .Lptr_args_loaded
    movq 24(%rbp), %rdi
    cmpl $4, %edx
    jb .Lptr_args_loaded
    cmpl $4, %r10d
    jb .Lptr_args_loaded
    movq 32(%rbp), %r8
    cmpl $5, %edx
    jb .Lptr_args_loaded
    cmpl $5, %r10d
    jb .Lptr_args_loaded
    movq 40(%rbp), %r9
.Lptr_args_loaded:
    cmpl %r11d, %edx
    je .Lptr_exact_sp
    movl %r10d, %ecx
    subl %edx, %ecx
    cmpl %r10d, %r11d
    jne .Lptr_partial_void
    leaq .Lptr_plain_info(%rip), %r10
    jmp .Lptr_partial_info
.Lptr_partial_void:
    leaq .Lptr_void_info(%rip), %r10
.Lptr_partial_info:
    movq (%r10,%rcx,8), %rcx
    movq %rcx, (%rbp,%rdx,8)
    leaq (%rbp,%rdx,8), %rbp
    jmp *%rax
.Lptr_exact_sp:
    cmpl $6, %r10d
    je .Lptr_exact_six
    leaq 8(%rbp,%r10,8), %rbp
    jmp *%rax
.Lptr_exact_six:
    addq $48, %rbp
    jmp *%rax

.Lptr_bco:
    movl 32(%rax), %edx
    cmpl %r11d, %edx
    ja .Lptr_build_pap
    cmpl %r11d, %edx
    je .Lptr_bco_exact
    xorl %r9d, %r9d
    jmp .Lptr_shift_args
.Lptr_bco_exact:
    addq $8, %rbp
    jmp stg_BCO_info@PLT
.Lptr_pap:
    movl 8(%rax), %edx
    cmpl %r11d, %edx
    ja .Lptr_copy_pap
    cmpl %r11d, %edx
    je .Lptr_pap_exact
    leaq .Lptr_plain_info(%rip), %r14
    movq (%r14,%rdx,8), %r14
    movl $1, %r9d
    jmp .Lptr_shift_args
.Lptr_pap_exact:
    leaq .Lptr_plain_info(%rip), %r14
    cmpl %r10d, %r11d
    jne .Lptr_pap_void_info
    movq (%r14,%rdx,8), %r14
    addq $8, %rbp
    jmp stg_PAP_apply@PLT
.Lptr_pap_void_info:
    movq (%rbp), %r14
    addq $8, %rbp
    jmp stg_PAP_apply@PLT

.Lptr_shift_args:
    xorl %ecx, %ecx
.Lptr_shift_loop:
    cmpl %edx, %ecx
    jae .Lptr_shift_done
    movq 8(%rbp,%rcx,8), %r8
    movq %r8, (%rbp,%rcx,8)
    incl %ecx
    jmp .Lptr_shift_loop
.Lptr_shift_done:
    movl %r10d, %ecx
    subl %edx, %ecx
    cmpl %r10d, %r11d
    jne .Lptr_shift_void
    leaq .Lptr_plain_info(%rip), %r8
    jmp .Lptr_shift_suffix
.Lptr_shift_void:
    leaq .Lptr_void_info(%rip), %r8
.Lptr_shift_suffix:
    movq (%r8,%rcx,8), %r8
    movq %r8, (%rbp,%rdx,8)
    testl %r9d, %r9d
    jne .Lptr_shift_pap
    jmp stg_BCO_info@PLT
.Lptr_shift_pap:
    jmp stg_PAP_apply@PLT

.Lptr_build_pap:
    leaq 24(,%r10,8), %rcx
    addq %rcx, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lptr_heap_gc
    leaq 8(%r12), %r8
    subq %rcx, %r8
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%r8)
    subl %r11d, %edx
    movl %edx, 8(%r8)
    movl %r10d, 12(%r8)
    movq %rbx, 16(%r8)
    leaq 8(%rbp), %rsi
    leaq 24(%r8), %rdi
    movl %r10d, %ecx
    rep movsq
    movq %r8, %rbx
    leaq 8(%rbp,%r10,8), %rbp
    jmp *(%rbp)
.Lptr_heap_gc:
    movq %rcx, {hp_alloc}(%r13)
    jmp __stg_gc_enter_1@PLT

.Lptr_copy_pap:
    movl 12(%rax), %r8d
    leal (%r8,%r10), %ecx
    leaq 24(,%rcx,8), %r9
    addq %r9, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lptr_copy_heap_gc
    leaq 8(%r12), %rcx
    subq %r9, %rcx
    movq stg_PAP_info@GOTPCREL(%rip), %r9
    movq %r9, (%rcx)
    subl %r11d, %edx
    movl %edx, 8(%rcx)
    leal (%r8,%r10), %edx
    movl %edx, 12(%rcx)
    movq 16(%rax), %r9
    movq %r9, 16(%rcx)
    movq %rcx, %rbx
    leaq 24(%rax), %rsi
    leaq 24(%rcx), %rdi
    movl %r8d, %ecx
    rep movsq
    leaq 8(%rbp), %rsi
    movl %r10d, %ecx
    rep movsq
    leaq 8(%rbp,%r10,8), %rbp
    jmp *(%rbp)
.Lptr_copy_heap_gc:
    movq %r9, {hp_alloc}(%r13)
    jmp __stg_gc_enter_1@PLT

    .section .data.rel.ro
    .balign 8
.Lptr_plain_info:
    .quad stg_ap_v_info
    .quad stg_ap_p_info
    .quad stg_ap_pp_info
    .quad stg_ap_ppp_info
    .quad stg_ap_pppp_info
    .quad stg_ap_ppppp_info
    .quad stg_ap_pppppp_info
.Lptr_void_info:
    .quad stg_ap_v_info
    .quad stg_ap_pv_info
    .quad stg_ap_ppv_info
    .quad stg_ap_pppv_info
    .section .rodata
.Lptr_bad:
    .asciz "pointer apply return"
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    options(att_syntax)
);
