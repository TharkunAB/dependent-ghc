#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("HEAP_INTROSPECTION_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static stg_AP_STACK_info: u8;
}

#[repr(C)]
struct ApStackValue {
    found: usize,
    value: *mut u8,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_get_ap_stack_value(ap: *mut u8, offset: usize) -> ApStackValue {
    unsafe {
        let untagged = ap.map_addr(|address| address & !CLOSURE_TAG_MASK);
        let info = AtomicPtr::from_ptr(untagged.cast::<*mut u8>()).load(Ordering::Acquire);
        if info == (&raw const stg_AP_STACK_info).cast_mut() {
            let slot = ap
                .wrapping_add(AP_STACK_PAYLOAD)
                .wrapping_add(offset.wrapping_mul(core::mem::size_of::<usize>()));
            ApStackValue {
                found: 1,
                value: slot.cast::<*mut u8>().read(),
            }
        } else {
            ApStackValue {
                found: 0,
                value: ap,
            }
        }
    }
}

core::arch::global_asm!(
    r#"
    .text
    .hidden ghc_rust_get_ap_stack_value
    .globl stg_getApStackValzh
    .type stg_getApStackValzh, @function
stg_getApStackValzh:
    movq %rbx, %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call ghc_rust_get_ap_stack_value@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_getApStackValzh, .-stg_getApStackValzh

    .globl stg_closureSizzezh
    .type stg_closureSizzezh, @function
stg_closureSizzezh:
    movq %rbx, %rdi
    andq $-8, %rdi
    subq $8, %rsp
    call heap_view_closureSize@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_closureSizzezh, .-stg_closureSizzezh
"#,
    options(att_syntax)
);
