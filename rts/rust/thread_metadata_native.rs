#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::sync::atomic::{AtomicPtr, AtomicU16, AtomicU32, Ordering};

include!(env!("THREAD_METADATA_LAYOUT_RS"));

#[repr(C)]
struct ThreadStatus {
    status: usize,
    capability: usize,
    locked: usize,
}

#[inline]
unsafe fn read_ptr(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).load(Ordering::Relaxed) }
}

// Note [Thread metadata primop returns]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The assembly entries keep STG arguments in R1 and R2. Status returns use
// R1, R2, and R3. The Rust helper reads the selected RTS way's TSO fields.
// These entries do not allocate on the STG heap or add a GC return frame.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_metadata_bound(tso: *mut u8) -> bool {
    cfg!(ghc_rts_threaded) && !unsafe { read_ptr(tso, TSO_BOUND) }.is_null()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_metadata_status(tso: *mut u8, out: *mut ThreadStatus) {
    unsafe {
        let what_next =
            AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast()).load(Ordering::Relaxed) as usize;
        let why_blocked =
            AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed) as usize;
        let flags = AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()).load(Ordering::Relaxed) as usize;
        let cap = read_ptr(tso, TSO_CAP);
        let status = if what_next == THREAD_COMPLETE_VALUE {
            BLOCKED_THREAD_COMPLETE_VALUE
        } else if what_next == THREAD_KILLED_VALUE {
            BLOCKED_THREAD_KILLED_VALUE
        } else {
            why_blocked & WHY_BLOCKED_MASK
        };
        out.write(ThreadStatus {
            status,
            capability: cap.add(CAP_NO).cast::<u32>().read() as usize,
            locked: usize::from(flags & TSO_LOCKED_VALUE != 0),
        });
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_thread_metadata_bound",
    ".hidden ghc_rust_thread_metadata_status",
);

core::arch::global_asm!(
    r#"
    .text
    .globl stg_labelThreadzh
    .type stg_labelThreadzh, @function
stg_labelThreadzh:
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call labelThread@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_labelThreadzh, .-stg_labelThreadzh

    .globl stg_isCurrentThreadBoundzh
    .type stg_isCurrentThreadBoundzh, @function
stg_isCurrentThreadBoundzh:
    movq {current_tso}(%r13), %rdi
    subq $8, %rsp
    call ghc_rust_thread_metadata_bound@PLT
    addq $8, %rsp
    movzbl %al, %ebx
    jmp *(%rbp)
    .size stg_isCurrentThreadBoundzh, .-stg_isCurrentThreadBoundzh

    .globl stg_threadLabelzh
    .type stg_threadLabelzh, @function
stg_threadLabelzh:
    movq {tso_label}(%rbx), %r14
    testq %r14, %r14
    jne .Lthread_label_present
    movq stg_DEAD_SLOT_closure@GOTPCREL(%rip), %r14
    xorl %ebx, %ebx
    jmp *(%rbp)
.Lthread_label_present:
    movl $1, %ebx
    jmp *(%rbp)
    .size stg_threadLabelzh, .-stg_threadLabelzh

    .globl stg_threadStatuszh
    .type stg_threadStatuszh, @function
stg_threadStatuszh:
    movq %rbx, %rdi
    subq $40, %rsp
    movq %rsp, %rsi
    call ghc_rust_thread_metadata_status@PLT
    movq (%rsp), %rbx
    movq 8(%rsp), %r14
    movq 16(%rsp), %rsi
    addq $40, %rsp
    jmp *(%rbp)
    .size stg_threadStatuszh, .-stg_threadStatuszh
"#,
    cap_reg_offset = const CAP_REG_OFFSET,
    current_tso = const REG_CURRENT_TSO,
    tso_label = const TSO_LABEL,
    options(att_syntax)
);
