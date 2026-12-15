#![no_std]

use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("CONSTRUCTOR_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
}

// Note [Native constructor heap checks]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Array constructors call the Rust allocation API after a nursery check.
// MutVar, MVar, TVar, and BCO constructors reserve words through Hp.
// A failed Hp check records HpAlloc and saves live pointers in a return frame.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_constructor_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { base.add(REG_CURRENT_NURSERY).cast::<*mut u8>().read() };
    let link = unsafe { nursery.add(NURSERY_LINK).cast::<*mut u8>().read() };
    if link.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

core::arch::global_asm!(".hidden ghc_rust_constructor_gc_needed");

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro new_pointer_array name, provider
    .globl \name
    .type \name, @function
\name:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_constructor_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .L\name\()_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call \provider@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Lconstructor_raise_heap_overflow
    movq %rax, %rbx
    jmp *(%rbp)
.L\name\()_gc:
    movq $0, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Larray_constructor_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq \name(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size \name, .-\name
    .endm

    new_pointer_array stg_newArrayzh, allocateMutArrPtrs
    new_pointer_array stg_newSmallArrayzh, allocateSmallMutArrPtrs

    .balign 8
    .quad 0x143
    .long {ret_small_type}
    .long 0
.Larray_constructor_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .globl stg_newMutVarzh
    .type stg_newMutVarzh, @function
stg_newMutVarzh:
    leaq {mutvar_size}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Lnew_mutvar_gc
    movq %rax, %r12
    leaq -{mutvar_bias}(%r12), %rax
    movq stg_MUT_VAR_DIRTY_info@GOTPCREL(%rip), %r11
    movq %r11, (%rax)
    movq %rbx, {mutvar_value}(%rax)
    movq %rax, %rbx
    jmp *(%rbp)
.Lnew_mutvar_gc:
    movq %rax, %r12
    movq ${mutvar_size}, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lone_pointer_constructor_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_newMutVarzh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_newMutVarzh, .-stg_newMutVarzh

    .globl stg_newTVarzh
    .type stg_newTVarzh, @function
stg_newTVarzh:
    leaq {tvar_size}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Lnew_tvar_gc
    movq %rax, %r12
    leaq -{tvar_bias}(%r12), %rax
    movq stg_TVAR_DIRTY_info@GOTPCREL(%rip), %r11
    movq %r11, (%rax)
    movq %rbx, {tvar_current}(%rax)
    leaq stg_END_STM_WATCH_QUEUE_closure(%rip), %r11
    movq %r11, {tvar_first_watch}(%rax)
    movq $0, {tvar_updates}(%rax)
    movq %rax, %rbx
    jmp *(%rbp)
.Lnew_tvar_gc:
    movq %rax, %r12
    movq ${tvar_size}, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lone_pointer_constructor_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_newTVarzh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_newTVarzh, .-stg_newTVarzh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lone_pointer_constructor_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11

    .globl stg_newMVarzh
    .type stg_newMVarzh, @function
stg_newMVarzh:
    leaq {mvar_size}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Lnew_mvar_gc
    movq %rax, %r12
    leaq -{mvar_bias}(%r12), %rax
    movq stg_MVAR_DIRTY_info@GOTPCREL(%rip), %r11
    movq %r11, (%rax)
    leaq stg_END_TSO_QUEUE_closure(%rip), %r11
    movq %r11, {mvar_head}(%rax)
    movq %r11, {mvar_tail}(%rax)
    movq %r11, {mvar_value}(%rax)
    movq %rax, %rbx
    jmp *(%rbp)
.Lnew_mvar_gc:
    movq %rax, %r12
    movq ${mvar_size}, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lno_pointer_constructor_gc_info(%rip), %rax
    movq %rax, (%rbp)
    leaq stg_newMVarzh(%rip), %rax
    movq %rax, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_newMVarzh, .-stg_newMVarzh

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lno_pointer_constructor_gc_info:
    movq 8(%rbp), %r11
    addq $16, %rbp
    jmp *%r11

    .globl stg_newBCOzh
    .type stg_newBCOzh, @function
stg_newBCOzh:
    movq {arr_bytes}(%r8), %rax
    addq $7, %rax
    shrq $3, %rax
    addq ${bco_header_words}, %rax
    shlq $3, %rax
    leaq (%r12,%rax), %rcx
    cmpq {hp_lim}(%r13), %rcx
    ja .Lnew_bco_gc
    movq %rcx, %r12
    movq %r12, %r10
    subq %rax, %r10
    addq $8, %r10
    movq stg_BCO_info@GOTPCREL(%rip), %r11
    movq %r11, (%r10)
    movq %rbx, {bco_instrs}(%r10)
    movq %r14, {bco_literals}(%r10)
    movq %rsi, {bco_ptrs}(%r10)
    movl %edi, {bco_arity}(%r10)
    movq %rax, %r11
    shrq $3, %r11
    movl %r11d, {bco_size}(%r10)
    movq {arr_bytes}(%r8), %rcx
    addq $7, %rcx
    shrq $3, %rcx
    leaq {arr_header}(%r8), %rsi
    leaq {bco_bitmap}(%r10), %rdi
    rep movsq
    movq %r10, %rbx
    jmp *(%rbp)
.Lnew_bco_gc:
    movq %rcx, %r12
    movq %rax, {hp_alloc}(%r13)
    subq $56, %rbp
    leaq .Lbco_constructor_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    movq %rdi, 32(%rbp)
    movq %r8, 40(%rbp)
    leaq stg_newBCOzh(%rip), %rax
    movq %rax, 48(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_newBCOzh, .-stg_newBCOzh

    .balign 8
    .quad 0xa06
    .long {ret_small_type}
    .long 0
.Lbco_constructor_gc_info:
    movq 48(%rbp), %r11
    movq 40(%rbp), %r8
    movq 32(%rbp), %rdi
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $56, %rbp
    jmp *%r11

.Lconstructor_raise_heap_overflow:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {heap_overflow_offset}(%r11), %rbx
    jmp stg_raisezh@PLT
"#,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    heap_overflow_offset = const IFACE_HEAP_OVERFLOW,
    ret_small_type = const RET_SMALL_TYPE,
    mutvar_size = const MUTVAR_SIZE,
    mutvar_bias = const MUTVAR_SIZE - 8,
    mutvar_value = const MUTVAR_VALUE,
    mvar_size = const MVAR_SIZE,
    mvar_bias = const MVAR_SIZE - 8,
    mvar_head = const MVAR_HEAD,
    mvar_tail = const MVAR_TAIL,
    mvar_value = const MVAR_VALUE,
    tvar_size = const TVAR_SIZE,
    tvar_bias = const TVAR_SIZE - 8,
    tvar_current = const TVAR_CURRENT,
    tvar_first_watch = const TVAR_FIRST_WATCH,
    tvar_updates = const TVAR_UPDATES,
    bco_header_words = const BCO_HEADER / 8,
    bco_instrs = const BCO_INSTRS,
    bco_literals = const BCO_LITERALS,
    bco_ptrs = const BCO_PTRS,
    bco_arity = const BCO_ARITY,
    bco_size = const BCO_SIZE,
    bco_bitmap = const BCO_BITMAP,
    arr_bytes = const ARR_BYTES,
    arr_header = const ARR_HEADER,
    options(att_syntax)
);
