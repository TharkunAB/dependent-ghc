#![no_std]

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("STARTUP_LAYOUT_RS"));
include!(env!("MUTABLE_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static stg_MUT_VAR_CLEAN_info: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    fn dirty_MUT_VAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void);
}

#[repr(C)]
struct CasResult {
    failed: usize,
    value: *mut c_void,
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

// Note [Native mutable primop fields]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The build-time probes measure closure and register-table offsets by RTS way.
// The current-thread counter includes allocation in the open nursery block.
// Match the Cmm offset from Hp when reading or setting that counter.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_cas_mut_var(
    mvar: *mut u8,
    old: *mut c_void,
    new: *mut c_void,
    base: *mut c_void,
) -> CasResult {
    let slot = unsafe { mvar.add(MUTVAR_VALUE).cast::<*mut c_void>() };
    match unsafe {
        AtomicPtr::from_ptr(slot).compare_exchange(old, new, Ordering::SeqCst, Ordering::SeqCst)
    } {
        Ok(_) => {
            let info = unsafe {
                AtomicPtr::from_ptr(mvar.add(MUTVAR_INFO).cast::<*mut c_void>())
                    .load(Ordering::Relaxed)
            };
            if info == (&raw const stg_MUT_VAR_CLEAN_info).cast_mut().cast() {
                unsafe { dirty_MUT_VAR(base, mvar, old) };
            }
            CasResult {
                failed: 0,
                value: new,
            }
        }
        Err(actual) => CasResult {
            failed: 1,
            value: actual,
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_is_empty_mvar(mvar: *const u8) -> usize {
    let value = unsafe {
        AtomicPtr::from_ptr(mvar.add(MVAR_VALUE).cast_mut().cast::<*mut c_void>())
            .load(Ordering::Relaxed)
    };
    (value == (&raw const stg_END_TSO_QUEUE_closure).cast_mut().cast()) as usize
}

#[inline]
unsafe fn current_tso(base: *const u8) -> *mut u8 {
    unsafe { read_ptr(base, REG_CURRENT_TSO) }
}

#[inline]
unsafe fn nursery_offset(base: *const u8, hp: *const u8) -> i64 {
    let nursery = unsafe { read_ptr(base, REG_CURRENT_NURSERY) };
    let start = unsafe { read_ptr(nursery, NURSERY_START) };
    hp.addr().wrapping_sub(start.addr()) as i64
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_thread_allocation_counter(base: *const u8, hp: *const u8) -> i64 {
    let tso = unsafe { current_tso(base) };
    let limit = unsafe { tso.add(TSO_ALLOC_LIMIT).cast::<i64>().read() };
    limit.wrapping_sub(unsafe { nursery_offset(base, hp) })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_other_thread_allocation_counter(tso: *const u8) -> i64 {
    unsafe { tso.add(TSO_ALLOC_LIMIT).cast::<i64>().read() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_set_thread_allocation_counter(
    base: *const u8,
    hp: *const u8,
    counter: i64,
) {
    let tso = unsafe { current_tso(base) };
    let offset = unsafe { nursery_offset(base, hp) };
    unsafe {
        tso.add(TSO_ALLOC_LIMIT)
            .cast::<i64>()
            .write(counter.wrapping_add(offset))
    };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_set_other_thread_allocation_counter(tso: *mut u8, counter: i64) {
    unsafe { tso.add(TSO_ALLOC_LIMIT).cast::<i64>().write(counter) };
}

core::arch::global_asm!(
    ".hidden ghc_rust_cas_mut_var",
    ".hidden ghc_rust_is_empty_mvar",
    ".hidden ghc_rust_get_thread_allocation_counter",
    ".hidden ghc_rust_get_other_thread_allocation_counter",
    ".hidden ghc_rust_set_thread_allocation_counter",
    ".hidden ghc_rust_set_other_thread_allocation_counter",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .globl stg_casMutVarzh
    .type stg_casMutVarzh, @function
stg_casMutVarzh:
    movq %rsi, %rdx
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %rcx
    subq $8, %rsp
    call ghc_rust_cas_mut_var@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_casMutVarzh, .-stg_casMutVarzh

    .globl stg_isEmptyMVarzh
    .type stg_isEmptyMVarzh, @function
stg_isEmptyMVarzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_is_empty_mvar@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_isEmptyMVarzh, .-stg_isEmptyMVarzh

    .globl stg_getThreadAllocationCounterzh
    .type stg_getThreadAllocationCounterzh, @function
stg_getThreadAllocationCounterzh:
    movq %r13, %rdi
    movq %r12, %rsi
    subq $8, %rsp
    call ghc_rust_get_thread_allocation_counter@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_getThreadAllocationCounterzh, .-stg_getThreadAllocationCounterzh

    .globl stg_getOtherThreadAllocationCounterzh
    .type stg_getOtherThreadAllocationCounterzh, @function
stg_getOtherThreadAllocationCounterzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_get_other_thread_allocation_counter@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_getOtherThreadAllocationCounterzh, .-stg_getOtherThreadAllocationCounterzh

    .globl stg_setThreadAllocationCounterzh
    .type stg_setThreadAllocationCounterzh, @function
stg_setThreadAllocationCounterzh:
    movq %r13, %rdi
    movq %r12, %rsi
    movq %rbx, %rdx
    subq $8, %rsp
    call ghc_rust_set_thread_allocation_counter@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_setThreadAllocationCounterzh, .-stg_setThreadAllocationCounterzh

    .globl stg_setOtherThreadAllocationCounterzh
    .type stg_setOtherThreadAllocationCounterzh, @function
stg_setOtherThreadAllocationCounterzh:
    movq %r14, %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call ghc_rust_set_other_thread_allocation_counter@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_setOtherThreadAllocationCounterzh, .-stg_setOtherThreadAllocationCounterzh
"#,
    options(att_syntax)
);
