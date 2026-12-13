#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicUsize, Ordering};

include!(env!("THREAD_CONTROL_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static RtsFlags: u8;
    fn createIOThread(cap: *mut c_void, stack_words: usize, closure: *mut c_void) -> *mut u8;
    fn scheduleThread(cap: *mut c_void, tso: *mut u8);
    fn scheduleThreadOn(cap: *mut c_void, cpu: usize, tso: *mut u8);
    fn syncDelay(iomgr: *mut c_void, tso: *mut c_void, us_delay: isize) -> bool;
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_control_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { read_ptr(base, REG_CURRENT_NURSERY) };
    if unsafe { read_ptr(nursery, NURSERY_LINK) }.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

// Note [Native fork and delay entries]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The fork entries check the nursery before createIOThread allocates a TSO.
// The GC frames preserve the closure argument and restart the entry. A fork
// copies its parent's async-exception flags before it schedules the child.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_control_fork(
    base: *mut u8,
    closure: *mut u8,
    cpu: usize,
    on_cpu: usize,
) -> *mut u8 {
    let cap = base.wrapping_sub(CAP_REG_OFFSET);
    let stack_words = unsafe {
        (&raw const RtsFlags)
            .add(FLAGS_INITIAL_STACK)
            .cast::<u32>()
            .read()
    };
    let child = unsafe { createIOThread(cap.cast(), stack_words as usize, closure.cast()) };
    let parent = unsafe { read_ptr(base, REG_CURRENT_TSO) };
    let mask = (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u16;
    let parent_flags =
        unsafe { AtomicU32::from_ptr(parent.add(TSO_FLAGS).cast()).load(Ordering::Relaxed) } as u16;
    let child_flags = unsafe { child.add(TSO_FLAGS).cast::<u16>() };
    unsafe { child_flags.write(child_flags.read() | (parent_flags & mask)) };
    if on_cpu == 0 {
        unsafe {
            scheduleThread(cap.cast(), child);
            AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast()).store(1, Ordering::Relaxed);
        }
    } else {
        unsafe { scheduleThreadOn(cap.cast(), cpu, child) };
    }
    child
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_control_delay(base: *mut u8, us_delay: isize) -> bool {
    let cap = base.wrapping_sub(CAP_REG_OFFSET);
    let iomgr = unsafe { read_ptr(cap, CAP_IOMGR) };
    let tso = unsafe { read_ptr(base, REG_CURRENT_TSO) };
    unsafe { syncDelay(iomgr.cast(), tso.cast(), us_delay) }
}

core::arch::global_asm!(
    ".hidden ghc_rust_thread_control_gc_needed",
    ".hidden ghc_rust_thread_control_fork",
    ".hidden ghc_rust_thread_control_delay",
);

core::arch::global_asm!(
    r#"
    .text
    .globl stg_forkzh
    .type stg_forkzh, @function
stg_forkzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_thread_control_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lfork_gc
    movq %r13, %rdi
    movq %rbx, %rsi
    xorl %edx, %edx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_thread_control_fork@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lfork_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lfork_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq stg_forkzh(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_forkzh, .-stg_forkzh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lfork_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11

    .globl stg_forkOnzh
    .type stg_forkOnzh, @function
stg_forkOnzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_thread_control_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .Lfork_on_gc
    movq %r13, %rdi
    movq %r14, %rsi
    movq %rbx, %rdx
    movl $1, %ecx
    subq $8, %rsp
    call ghc_rust_thread_control_fork@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lfork_on_gc:
    movq $0, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Lfork_on_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_forkOnzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_forkOnzh, .-stg_forkOnzh

    .balign 8
    .quad 0x143
    .long {ret_small_type}
    .long 0
.Lfork_on_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .globl stg_yieldzh
    .type stg_yieldzh, @function
stg_yieldzh:
    leaq -{cap_reg_offset}(%r13), %r11
    movl $1, {cap_context_switch}(%r11)
    jmp stg_yield_noregs
    .size stg_yieldzh, .-stg_yieldzh

    .globl stg_yield_noregs
    .type stg_yield_noregs, @function
stg_yield_noregs:
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_yielding}, {reg_ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSched@PLT
    .size stg_yield_noregs, .-stg_yield_noregs

    .globl stg_block_noregs
    .type stg_block_noregs, @function
stg_block_noregs:
    movq {current_tso}(%r13), %r11
    movw ${thread_run_ghc}, {tso_what_next}(%r11)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSched@PLT
    .size stg_block_noregs, .-stg_block_noregs

    .globl stg_delayzh
    .type stg_delayzh, @function
stg_delayzh:
    movq %r13, %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call ghc_rust_thread_control_delay@PLT
    addq $8, %rsp
    testb %al, %al
    jne stg_block_noregs
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {iface_heap_overflow}(%r11), %rbx
    jmp stg_raisezh@PLT
    .size stg_delayzh, .-stg_delayzh
"#,
    hp_alloc = const REG_HP_ALLOC,
    current_tso = const REG_CURRENT_TSO,
    tso_what_next = const TSO_WHAT_NEXT,
    reg_ret = const REG_RET,
    cap_reg_offset = const CAP_REG_OFFSET,
    cap_context_switch = const CAP_CONTEXT_SWITCH,
    thread_run_ghc = const THREAD_RUN_GHC_VALUE,
    thread_blocked = const THREAD_BLOCKED_VALUE,
    thread_yielding = const THREAD_YIELDING_VALUE,
    iface_heap_overflow = const IFACE_HEAP_OVERFLOW,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
