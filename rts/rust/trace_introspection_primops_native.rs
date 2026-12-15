#![no_std]

use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("TRACE_INTROSPECTION_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    fn lookupIPE(info: *mut u8, out: *mut u8) -> bool;
}

// Note [Disabled trace primops]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The native Rust RTS currently rejects trace options in initTracing.
// User event primops therefore return without writing an event.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_where_from(closure: *mut u8, out: *mut u8) -> usize {
    unsafe {
        let untagged = closure.map_addr(|address| address & !CLOSURE_TAG_MASK);
        let info = AtomicPtr::from_ptr(untagged.cast::<*mut u8>()).load(Ordering::Acquire);
        usize::from(lookupIPE(info, out))
    }
}

core::arch::global_asm!(
    r#"
    .text
    .hidden ghc_rust_where_from
    .globl stg_whereFromzh
    .type stg_whereFromzh, @function
stg_whereFromzh:
    movq %rbx, %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call ghc_rust_where_from@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_whereFromzh, .-stg_whereFromzh

    .globl stg_traceEventzh
    .type stg_traceEventzh, @function
stg_traceEventzh:
    jmp *(%rbp)
    .size stg_traceEventzh, .-stg_traceEventzh

    .globl stg_traceBinaryEventzh
    .type stg_traceBinaryEventzh, @function
stg_traceBinaryEventzh:
    jmp *(%rbp)
    .size stg_traceBinaryEventzh, .-stg_traceBinaryEventzh

    .globl stg_traceMarkerzh
    .type stg_traceMarkerzh, @function
stg_traceMarkerzh:
    jmp *(%rbp)
    .size stg_traceMarkerzh, .-stg_traceMarkerzh
"#,
    options(att_syntax)
);
