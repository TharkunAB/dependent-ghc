#![no_std]

use core::sync::atomic::{AtomicI32, AtomicU16, AtomicU32, AtomicUsize, Ordering};

include!(env!("STARTUP_LAYOUT_RS"));
include!(env!("HEAPSTACK_LAYOUT_RS"));

#[repr(C)]
struct HeapCheckResult {
    hp: *mut u8,
    reason: usize,
}

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

// Note [Heap check and scheduler return]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A heap check increments Hp before it tests HpLim. HpAlloc records that
// increment in bytes. Remove it before the scheduler saves Hp. A nursery
// switch can resume the stack frame without a scheduler round trip.
// Otherwise the entry saves a return reason and leaves the frame on Sp.

/// Resolve one heap or stack check failure for the active STG thread.
///
/// # Safety
///
/// `base` must point to a running register table. `hp` must be its live Hp.
/// The current TSO and nursery must be valid.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_heap_check(base: *mut u8, hp: *mut u8) -> HeapCheckResult {
    unsafe {
        let hp_lim = read_ptr(base, REG_HP_LIM);
        let nursery = read_ptr(base, REG_CURRENT_NURSERY);
        let tso = read_ptr(base, REG_CURRENT_TSO);
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        let mut hp = hp;
        let reason;

        if hp.addr() > hp_lim.addr() {
            let hp_alloc = base.add(REG_HP_ALLOC).cast::<usize>().read();
            hp = hp.wrapping_sub(hp_alloc);
            if hp_lim.is_null() {
                reason = THREAD_YIELDING;
            } else {
                let next = read_ptr(nursery, NURSERY_LINK);
                if hp_alloc > BLOCK_SIZE || next.is_null() {
                    reason = HEAP_OVERFLOW;
                } else {
                    base.add(REG_HP_ALLOC).cast::<usize>().write(0);

                    let old_start = read_ptr(nursery, NURSERY_START);
                    let old_free = hp.wrapping_add(core::mem::size_of::<usize>());
                    write_ptr(nursery, NURSERY_FREE, old_free);
                    let old_words = old_free.addr().wrapping_sub(old_start.addr()) / 8;
                    let old_bytes = old_free.addr().wrapping_sub(old_start.addr());
                    let limit = tso.add(TSO_ALLOC_LIMIT).cast::<i64>();
                    limit.write(limit.read().wrapping_sub(old_bytes as i64));
                    let total = cap.add(CAP_TOTAL_ALLOCATED).cast::<u64>();
                    total.write(total.read().wrapping_add(old_words as u64));

                    write_ptr(base, REG_CURRENT_NURSERY, next);
                    let start = read_ptr(next, NURSERY_START);
                    write_ptr(next, NURSERY_FREE, start);
                    let blocks = next.add(NURSERY_BLOCKS).cast::<u32>().read() as usize;
                    let next_hp = start.wrapping_sub(8);
                    let next_lim = start.wrapping_add(blocks * BLOCK_SIZE).wrapping_sub(1);
                    write_ptr(base, REG_HP_LIM, next_lim);
                    hp = next_hp;

                    let context_switch = AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast())
                        .load(Ordering::Relaxed);
                    let interrupt =
                        AtomicI32::from_ptr(cap.add(CAP_INTERRUPT).cast()).load(Ordering::Relaxed);
                    let alloc_limit = limit.read();
                    let flags =
                        AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()).load(Ordering::Relaxed);
                    if context_switch == 0
                        && interrupt == 0
                        && (alloc_limit >= 0 || flags & (TSO_ALLOC_LIMIT_FLAG as u32) == 0)
                    {
                        return HeapCheckResult { hp, reason: 0 };
                    }
                    reason = THREAD_YIELDING;
                }
            }
        } else {
            let next = read_ptr(nursery, NURSERY_LINK);
            if next.is_null()
                || AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
                    >= large_alloc_lim
            {
                reason = HEAP_OVERFLOW;
            } else {
                reason = STACK_OVERFLOW;
            }
        }

        AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
            .store(THREAD_RUN_GHC as u16, Ordering::Relaxed);
        base.add(REG_RET).cast::<usize>().write(reason);
        HeapCheckResult { hp, reason }
    }
}

// The entries use the native x86-64 STG convention. R1 is rbx, R2 is r14,
// R3 is rsi, R4 is rdi, R5 is r8, Sp is rbp, Hp is r12, BaseReg is r13.
// Return-frame info tables use the same RET_SMALL metadata as Cmm.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_gc_noregs
    .type stg_gc_noregs, @function
stg_gc_noregs:
    subq $8, %rsp
    movq %r13, %rdi
    movq %r12, %rsi
    call ghc_rust_heap_check
    addq $8, %rsp
    movq %rax, %r12
    testq %rdx, %rdx
    je .Lgc_resume
    movq %r13, %rbx
    jmp stg_returnToSched
.Lgc_resume:
    jmp *(%rbp)
    .size stg_gc_noregs, .-stg_gc_noregs

    .globl __stg_gc_enter_1
    .type __stg_gc_enter_1, @function
__stg_gc_enter_1:
    subq $16, %rbp
    leaq stg_enter_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs
    .size __stg_gc_enter_1, .-__stg_gc_enter_1

    .balign 8
    .quad 1
    .long 30
    .long 0
    .globl stg_enter_info
    .type stg_enter_info, @function
stg_enter_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp stg_ap_0_fast

    .globl stg_gc_unpt_r1
    .type stg_gc_unpt_r1, @function
stg_gc_unpt_r1:
    subq $16, %rbp
    leaq stg_ret_p_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_unpt_r1, .-stg_gc_unpt_r1

    .globl stg_gc_unbx_r1
    .type stg_gc_unbx_r1, @function
stg_gc_unbx_r1:
    subq $16, %rbp
    leaq stg_ret_n_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_unbx_r1, .-stg_gc_unbx_r1

    .globl stg_gc_f1
    .type stg_gc_f1, @function
stg_gc_f1:
    subq $16, %rbp
    leaq stg_ret_f_info(%rip), %rax
    movq %rax, (%rbp)
    movss %xmm1, 8(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_f1, .-stg_gc_f1

    .globl stg_gc_d1
    .type stg_gc_d1, @function
stg_gc_d1:
    subq $16, %rbp
    leaq stg_ret_d_info(%rip), %rax
    movq %rax, (%rbp)
    movsd %xmm1, 8(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_d1, .-stg_gc_d1

    .globl stg_gc_l1
    .type stg_gc_l1, @function
stg_gc_l1:
    subq $16, %rbp
    leaq stg_ret_l_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_l1, .-stg_gc_l1

    .balign 8
    .quad 0
    .long 30
    .long 0
    .globl stg_ret_v_info
    .type stg_ret_v_info, @function
stg_ret_v_info:
    addq $8, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 1
    .long 30
    .long 0
    .globl stg_ret_p_info
    .type stg_ret_p_info, @function
stg_ret_p_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 0x41
    .long 30
    .long 0
    .globl stg_ret_n_info
    .type stg_ret_n_info, @function
stg_ret_n_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 0x41
    .long 30
    .long 0
    .globl stg_ret_f_info
    .type stg_ret_f_info, @function
stg_ret_f_info:
    movss 8(%rbp), %xmm1
    addq $16, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 0x41
    .long 30
    .long 0
    .globl stg_ret_d_info
    .type stg_ret_d_info, @function
stg_ret_d_info:
    movsd 8(%rbp), %xmm1
    addq $16, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 0x41
    .long 30
    .long 0
    .globl stg_ret_l_info
    .type stg_ret_l_info, @function
stg_ret_l_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp *(%rbp)

    .globl stg_gc_pp
    .type stg_gc_pp, @function
stg_gc_pp:
    subq $24, %rbp
    leaq .Lgc_pp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_pp, .-stg_gc_pp
    .balign 8
    .quad 2
    .long 30
    .long 0
.Lgc_pp_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *(%rbp)

    .globl stg_gc_ppp
    .type stg_gc_ppp, @function
stg_gc_ppp:
    subq $32, %rbp
    leaq .Lgc_ppp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_ppp, .-stg_gc_ppp
    .balign 8
    .quad 3
    .long 30
    .long 0
.Lgc_ppp_info:
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *(%rbp)

    .globl stg_gc_pppp
    .type stg_gc_pppp, @function
stg_gc_pppp:
    subq $40, %rbp
    leaq .Lgc_pppp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    movq %rdi, 32(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_pppp, .-stg_gc_pppp
    .balign 8
    .quad 4
    .long 30
    .long 0
.Lgc_pppp_info:
    movq 32(%rbp), %rdi
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $40, %rbp
    jmp *(%rbp)

    .globl stg_gc_ppppp
    .type stg_gc_ppppp, @function
stg_gc_ppppp:
    subq $48, %rbp
    leaq .Lgc_ppppp_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    movq %rdi, 32(%rbp)
    movq %r8, 40(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_ppppp, .-stg_gc_ppppp
    .balign 8
    .quad 5
    .long 30
    .long 0
.Lgc_ppppp_info:
    movq 40(%rbp), %r8
    movq 32(%rbp), %rdi
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $48, %rbp
    jmp *(%rbp)

    .globl stg_gc_ip
    .type stg_gc_ip, @function
stg_gc_ip:
    subq $24, %rbp
    leaq .Lgc_ip_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_ip, .-stg_gc_ip
    .balign 8
    .quad 0x42
    .long 30
    .long 0
.Lgc_ip_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *(%rbp)

    .globl stg_gc_pi
    .type stg_gc_pi, @function
stg_gc_pi:
    subq $24, %rbp
    leaq .Lgc_pi_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_pi, .-stg_gc_pi
    .balign 8
    .quad 0x82
    .long 30
    .long 0
.Lgc_pi_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *(%rbp)

    .globl stg_gc_ii
    .type stg_gc_ii, @function
stg_gc_ii:
    subq $24, %rbp
    leaq .Lgc_ii_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_ii, .-stg_gc_ii
    .balign 8
    .quad 0xc2
    .long 30
    .long 0
.Lgc_ii_info:
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *(%rbp)

    .globl stg_gc_bpp
    .type stg_gc_bpp, @function
stg_gc_bpp:
    subq $32, %rbp
    leaq .Lgc_bpp_info(%rip), %rax
    movq %rax, (%rbp)
    movb %bl, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    jmp stg_gc_noregs
    .size stg_gc_bpp, .-stg_gc_bpp
    .balign 8
    .quad 0x43
    .long 30
    .long 0
.Lgc_bpp_info:
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movb 8(%rbp), %bl
    addq $32, %rbp
    jmp *(%rbp)
"#,
    options(att_syntax)
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_yield_to_interpreter
    .type stg_yield_to_interpreter, @function
stg_yield_to_interpreter:
    movq {current_tso}(%r13), %rax
    movw ${interpret}, {what_next}(%rax)
    movq ${yielding}, {ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSchedNotPaused@PLT
    .size stg_yield_to_interpreter, .-stg_yield_to_interpreter
"#,
    current_tso = const REG_CURRENT_TSO,
    what_next = const TSO_WHAT_NEXT,
    interpret = const THREAD_INTERPRET,
    yielding = const THREAD_YIELDING,
    ret = const REG_RET,
    options(att_syntax)
);
