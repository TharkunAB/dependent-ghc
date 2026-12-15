#![no_std]
#![cfg(not(ghc_rts_profiling))]

include!(env!("AP_ENTRY_NATIVE_LAYOUT_RS"));

const _: () = assert!(TAG_MASK_VALUE == 7);

// Note [Native AP entry stack]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Check the stack before installing the update frame. A failed check enters
// the AP again after collection because the AP may become a blackhole.
// Copy the AP payload above the update frame. A BCO needs an interpreter
// frame in addition to the update frame and copied arguments. AP_NOUPD uses
// the same function dispatch without installing an update frame.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long {ap_type}
    .long 0
    .globl stg_AP_info
    .type stg_AP_info, @function
stg_AP_info:
    movslq {ap_n_args}(%rbx), %rax
    leaq {update_bytes}+2(,%rax,8), %r11
    movq %rbp, %r10
    subq %r11, %r10
    cmpq %r15, %r10
    jb .Lap_entry_stack_gc

    movq stg_upd_frame_info@GOTPCREL(%rip), %r11
    movq %r11, -{update_bytes}(%rbp)
    movq %rbx, -{updatee_bias}(%rbp)
    subq ${update_bytes}, %rbp
    leaq (,%rax,8), %r11
    subq %r11, %rbp

    movq %rbx, %r10
    movq %rax, %rcx
    leaq {ap_payload}(%r10), %rsi
    movq %rbp, %rdi
    rep movsq
    movq {ap_fun}(%r10), %rbx

.Lap_entry_dispatch:
    movq %rbx, %rax
    andq $-8, %rax
    movq (%rax), %rax
    movslq -{fun_type_back}(%rax), %rcx
    cmpq ${arg_gen}, %rcx
    je .Lap_entry_slow_apply
    cmpq ${arg_gen_big}, %rcx
    je .Lap_entry_slow_apply
    cmpq ${arg_bco}, %rcx
    je .Lap_entry_bco
    movq stg_ap_stack_entries@GOTPCREL(%rip), %rax
    jmp *(%rax,%rcx,8)

.Lap_entry_slow_apply:
    movslq -{fun_slow_apply_back}(%rax), %rcx
    addq %rcx, %rax
    jmp *%rax

.Lap_entry_bco:
    subq $16, %rbp
    leaq stg_apply_interp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_yield_to_interpreter@PLT

.Lap_entry_stack_gc:
    jmp __stg_gc_enter_1@PLT
    .size stg_AP_info, .-stg_AP_info

    .balign 8
    .quad 0
    .long {ap_type}
    .long 0
    .globl stg_AP_NOUPD_info
    .type stg_AP_NOUPD_info, @function
stg_AP_NOUPD_info:
    movslq {ap_n_args}(%rbx), %rax
    leaq 16(,%rax,8), %r11
    movq %rbp, %r10
    subq %r11, %r10
    cmpq %r15, %r10
    jb .Lap_entry_stack_gc

    movq %rbx, %r10
    leaq (,%rax,8), %r11
    subq %r11, %rbp
    movq %rax, %rcx
    leaq {ap_payload}(%r10), %rsi
    movq %rbp, %rdi
    rep movsq
    movq {ap_fun}(%r10), %rbx
    jmp .Lap_entry_dispatch
    .size stg_AP_NOUPD_info, .-stg_AP_NOUPD_info
"#,
    ap_type = const AP_TYPE,
    ap_n_args = const AP_N_ARGS,
    ap_fun = const AP_FUN,
    ap_payload = const AP_PAYLOAD,
    update_bytes = const UPDATE_FRAME_BYTES,
    updatee_bias = const UPDATE_FRAME_BYTES - 8,
    fun_type_back = const FUN_TYPE_BACK,
    fun_slow_apply_back = const FUN_SLOW_APPLY_BACK,
    arg_gen = const ARG_GEN_VALUE,
    arg_gen_big = const ARG_GEN_BIG_VALUE,
    arg_bco = const ARG_BCO_VALUE,
    options(att_syntax)
);
