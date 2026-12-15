#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("ATOMIC_MODIFY_NATIVE_LAYOUT_RS"));

type Ptr = *mut u8;

#[repr(C)]
struct ModifyResult {
    old: Ptr,
    application: Ptr,
}

unsafe extern "C" {
    static stg_ap_2_upd_info: u8;
    static stg_sel_0_upd_info: u8;
    static stg_MUT_VAR_CLEAN_info: u8;
    fn dirty_MUT_VAR(base: *mut c_void, mvar: *mut u8, old: *mut c_void);
}

// Note [Atomic modify publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Initialize the application thunk before publishing it through the MutVar.
// A failed CAS replaces its old argument and retries. The selector thunk
// shares the application when the primop returns both the old and new values.
// If the MutVar was clean, record its removed value after a successful CAS.

/// Publish an application thunk through a MutVar and return its old value.
///
/// # Safety
///
/// `application` and optional `selector` are fresh heap objects. `mvar` is a
/// live MutVar. `base` belongs to the calling capability.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_atomic_modify_mut_var(
    base: Ptr,
    mvar: Ptr,
    function: Ptr,
    application: Ptr,
    selector: Ptr,
) -> ModifyResult {
    unsafe {
        application
            .add(THUNK_INFO)
            .cast::<Ptr>()
            .write((&raw const stg_ap_2_upd_info).cast_mut());
        application
            .add(THUNK_PAYLOAD_0)
            .cast::<Ptr>()
            .write(function);
        if !selector.is_null() {
            selector
                .add(THUNK_INFO)
                .cast::<Ptr>()
                .write((&raw const stg_sel_0_upd_info).cast_mut());
            selector
                .add(THUNK_PAYLOAD_0)
                .cast::<Ptr>()
                .write(application);
        }

        let value = AtomicPtr::from_ptr(mvar.add(MUTVAR_VALUE).cast::<Ptr>());
        let replacement = if selector.is_null() {
            application
        } else {
            selector
        };
        let old = loop {
            let old = value.load(Ordering::Relaxed);
            application.add(THUNK_PAYLOAD_1).cast::<Ptr>().write(old);
            if value
                .compare_exchange(old, replacement, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                break old;
            }
        };
        let info = AtomicPtr::from_ptr(mvar.add(MUTVAR_INFO).cast::<Ptr>()).load(Ordering::Relaxed);
        if info == (&raw const stg_MUT_VAR_CLEAN_info).cast_mut() {
            dirty_MUT_VAR(base.cast(), mvar, old.cast());
        }
        ModifyResult { old, application }
    }
}

// Note [Atomic modify GC restart]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep the MutVar and function in a pointer-marked frame on heap exhaustion.
// The return frame restores both registers before it retries the primop.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_atomicModifyMutVar2zh
    .type stg_atomicModifyMutVar2zh, @function
stg_atomicModifyMutVar2zh:
    leaq {two_total}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Latomic_two_gc
    movq %rax, %r12
    leaq -{app_bias}(%r12), %rcx
    leaq -{one_size}(%rcx), %r8
    jmp .Latomic_modify
.Latomic_two_gc:
    movq %rax, %r12
    movq ${two_total}, {hp_alloc}(%r13)
    leaq stg_atomicModifyMutVar2zh(%rip), %r11
    jmp .Latomic_gc
    .size stg_atomicModifyMutVar2zh, .-stg_atomicModifyMutVar2zh

    .globl stg_atomicModifyMutVarzuzh
    .type stg_atomicModifyMutVarzuzh, @function
stg_atomicModifyMutVarzuzh:
    leaq {two_size}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Latomic_one_gc
    movq %rax, %r12
    leaq -{app_bias}(%r12), %rcx
    xorl %r8d, %r8d
    jmp .Latomic_modify
.Latomic_one_gc:
    movq %rax, %r12
    movq ${two_size}, {hp_alloc}(%r13)
    leaq stg_atomicModifyMutVarzuzh(%rip), %r11
    jmp .Latomic_gc
    .size stg_atomicModifyMutVarzuzh, .-stg_atomicModifyMutVarzuzh

.Latomic_modify:
    movq %r13, %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call ghc_rust_atomic_modify_mut_var@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)

.Latomic_gc:
    subq $32, %rbp
    leaq .Latomic_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %r11, 24(%rbp)
    jmp stg_gc_noregs@PLT

    .balign 8
    .quad {gc_bitmap}
    .long {ret_small_type}
    .long 0
.Latomic_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11
"#,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    one_size = const THUNK_ONE_BYTES,
    two_size = const THUNK_TWO_BYTES,
    two_total = const THUNK_ONE_BYTES + THUNK_TWO_BYTES,
    app_bias = const THUNK_TWO_BYTES - 8,
    gc_bitmap = const GC_FRAME_BITMAP,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
