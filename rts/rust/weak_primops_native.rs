#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::hint::spin_loop;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("WEAK_PRIMOPS_LAYOUT_RS"));

const _: () = assert!(CON_INFO_TABLE_BYTES == 24);

unsafe extern "C" {
    static n_capabilities: u32;
    static nonmoving_write_barrier_enabled: usize;
    static stg_WEAK_info: u8;
    static stg_DEAD_WEAK_info: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_C_FINALIZER_LIST_info: u8;
    static stg_NO_FINALIZER_closure: u8;
    fn yieldThread();
    fn updateRemembSetPushClosure_(base: *mut c_void, old: *mut c_void);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn ghc_rust_run_c_finalizers(head: *mut u8, payload_offset: usize);
}

#[repr(C)]
struct WeakResult {
    code: usize,
    value: *mut u8,
}

#[repr(C)]
struct FinalizerArgs {
    fptr: usize,
    ptr: usize,
    flag: usize,
    eptr: usize,
    weak: *mut u8,
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

#[inline]
unsafe fn info_slot(weak: *mut u8) -> &'static AtomicPtr<u8> {
    unsafe { AtomicPtr::from_ptr(weak.add(WEAK_INFO).cast()) }
}

#[inline]
fn no_finalizer() -> *mut u8 {
    (&raw const stg_NO_FINALIZER_closure).cast_mut()
}

#[inline]
unsafe fn barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe {
            AtomicUsize::from_ptr((&raw const nonmoving_write_barrier_enabled).cast_mut())
                .load(Ordering::Relaxed)
                != 0
        }
}

#[inline]
unsafe fn lock_weak(weak: *mut u8) -> *mut u8 {
    let slot = unsafe { info_slot(weak) };
    if !cfg!(ghc_rts_threaded)
        || unsafe {
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
        } == 1
    {
        return slot.load(Ordering::Relaxed);
    }
    let whitehole = (&raw const stg_WHITEHOLE_info).cast_mut();
    loop {
        for _ in 0..SPIN_COUNT_VALUE {
            let previous = slot.swap(whitehole, Ordering::SeqCst);
            if previous != whitehole {
                return previous;
            }
            spin_loop();
        }
        unsafe { yieldThread() };
    }
}

#[inline]
unsafe fn unlock_weak(weak: *mut u8, info: *mut u8) {
    unsafe { info_slot(weak).store(info, Ordering::Release) };
}

// Note [Native weak primop frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Allocation entries preserve all live inputs before they request GC. The
// mkWeak frame has three closure pointers. The C-finalizer frame has one
// closure pointer; its other inputs are foreign addresses or machine words.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_weak_create(
    base: *mut u8,
    weak: *mut u8,
    key: *mut u8,
    value: *mut u8,
    finalizer: *mut u8,
) -> *mut u8 {
    unsafe {
        write_ptr(weak, WEAK_INFO, (&raw const stg_WEAK_info).cast_mut());
        write_ptr(weak, WEAK_CFINALIZERS, no_finalizer());
        write_ptr(weak, WEAK_KEY, key);
        write_ptr(weak, WEAK_VALUE, value);
        write_ptr(weak, WEAK_FINALIZER, finalizer);
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        let old_head = read_ptr(cap, CAP_WEAK_HD);
        write_ptr(weak, WEAK_LINK, old_head);
        write_ptr(cap, CAP_WEAK_HD, weak);
        if read_ptr(cap, CAP_WEAK_TL).is_null() {
            write_ptr(cap, CAP_WEAK_TL, weak);
        }
        weak
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_weak_add_finalizer(
    base: *mut u8,
    node: *mut u8,
    args: *const FinalizerArgs,
) -> bool {
    unsafe {
        let args = &*args;
        write_ptr(
            node,
            CFINALIZER_INFO,
            (&raw const stg_C_FINALIZER_LIST_info).cast_mut(),
        );
        node.add(CFINALIZER_FPTR).cast::<usize>().write(args.fptr);
        node.add(CFINALIZER_PTR).cast::<usize>().write(args.ptr);
        node.add(CFINALIZER_EPTR).cast::<usize>().write(args.eptr);
        node.add(CFINALIZER_FLAG).cast::<usize>().write(args.flag);
        let weak = args.weak;
        let info = lock_weak(weak);
        if info == (&raw const stg_DEAD_WEAK_info).cast_mut() {
            unlock_weak(weak, info);
            return false;
        }
        let old = read_ptr(weak, WEAK_CFINALIZERS);
        if barrier_enabled() {
            updateRemembSetPushClosure_(base.cast(), old.cast());
        }
        write_ptr(node, CFINALIZER_LINK, old);
        write_ptr(weak, WEAK_CFINALIZERS, node);
        unlock_weak(weak, info);
        recordClosureMutated(base.wrapping_sub(CAP_REG_OFFSET).cast(), weak.cast());
        true
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_weak_finalize(weak: *mut u8) -> WeakResult {
    unsafe {
        let info = lock_weak(weak);
        if info == (&raw const stg_DEAD_WEAK_info).cast_mut() {
            unlock_weak(weak, info);
            return WeakResult {
                code: 0,
                value: no_finalizer(),
            };
        }
        let finalizer = read_ptr(weak, WEAK_FINALIZER);
        let callbacks = read_ptr(weak, WEAK_CFINALIZERS);
        unlock_weak(weak, (&raw const stg_DEAD_WEAK_info).cast_mut());
        if callbacks != no_finalizer() {
            ghc_rust_run_c_finalizers(callbacks, CFINALIZER_LINK);
        }
        WeakResult {
            code: usize::from(finalizer != no_finalizer()),
            value: finalizer,
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_weak_deref(base: *mut u8, weak: *mut u8) -> WeakResult {
    unsafe {
        let mut info = info_slot(weak).load(Ordering::Acquire);
        if info == (&raw const stg_WHITEHOLE_info).cast_mut() {
            info = lock_weak(weak);
            unlock_weak(weak, info);
        }
        if info == (&raw const stg_WEAK_info).cast_mut() {
            let value = read_ptr(weak, WEAK_VALUE);
            if barrier_enabled() {
                updateRemembSetPushClosure_(base.cast(), value.cast());
            }
            WeakResult { code: 1, value }
        } else {
            WeakResult {
                code: 0,
                value: weak,
            }
        }
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_weak_create",
    ".hidden ghc_rust_weak_add_finalizer",
    ".hidden ghc_rust_weak_finalize",
    ".hidden ghc_rust_weak_deref",
);

core::arch::global_asm!(
    r#"
    .section .rodata
.Lc_finalizer_list_description:
    .asciz "C_FINALIZER_LIST"
.Lc_finalizer_list_message:
    .asciz "C_FINALIZER_LIST object (%p) entered!"
    .text
    .balign 8
    .quad .Lc_finalizer_list_description - stg_C_FINALIZER_LIST_info
    .quad (4 << 32) | 1
    .long {constr_type}
    .long 0
    .globl stg_C_FINALIZER_LIST_info
    .type stg_C_FINALIZER_LIST_info, @object
stg_C_FINALIZER_LIST_info:
    leaq .Lc_finalizer_list_message(%rip), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_C_FINALIZER_LIST_info, .-stg_C_FINALIZER_LIST_info

    .globl stg_mkWeakNoFinalizzerzh
    .type stg_mkWeakNoFinalizzerzh, @function
stg_mkWeakNoFinalizzerzh:
    movq stg_NO_FINALIZER_closure@GOTPCREL(%rip), %rsi
    jmp stg_mkWeakzh
    .size stg_mkWeakNoFinalizzerzh, .-stg_mkWeakNoFinalizzerzh

    .globl stg_mkWeakzh
    .type stg_mkWeakzh, @function
stg_mkWeakzh:
    leaq {weak_bytes}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Lmk_weak_gc
    movq %rax, %r12
    movq %rsi, %r8
    leaq -{weak_bias}(%r12), %rsi
    movq %r13, %rdi
    movq %rbx, %rdx
    movq %r14, %rcx
    subq $8, %rsp
    call ghc_rust_weak_create@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lmk_weak_gc:
    movq %rax, %r12
    movq ${weak_bytes}, {hp_alloc}(%r13)
    subq $40, %rbp
    leaq .Lmk_weak_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    leaq stg_mkWeakzh(%rip), %rax
    movq %rax, 32(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_mkWeakzh, .-stg_mkWeakzh

    .balign 8
    .quad 0x204
    .long {ret_small_type}
    .long 0
.Lmk_weak_gc_info:
    movq 32(%rbp), %r11
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $40, %rbp
    jmp *%r11

    .globl stg_addCFinalizzerToWeakzh
    .type stg_addCFinalizzerToWeakzh, @function
stg_addCFinalizzerToWeakzh:
    leaq {cfinalizer_bytes}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Ladd_c_finalizer_gc
    movq %rax, %r12
    leaq -{cfinalizer_bias}(%r12), %rax
    subq $56, %rsp
    movq %rbx, (%rsp)
    movq %r14, 8(%rsp)
    movq %rsi, 16(%rsp)
    movq %rdi, 24(%rsp)
    movq %r8, 32(%rsp)
    movq %r13, %rdi
    movq %rax, %rsi
    movq %rsp, %rdx
    call ghc_rust_weak_add_finalizer@PLT
    addq $56, %rsp
    movzbl %al, %ebx
    jmp *(%rbp)
.Ladd_c_finalizer_gc:
    movq %rax, %r12
    movq ${cfinalizer_bytes}, {hp_alloc}(%r13)
    subq $56, %rbp
    leaq .Ladd_c_finalizer_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    movq %rdi, 32(%rbp)
    movq %r8, 40(%rbp)
    leaq stg_addCFinalizzerToWeakzh(%rip), %rax
    movq %rax, 48(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_addCFinalizzerToWeakzh, .-stg_addCFinalizzerToWeakzh

    .balign 8
    .quad 0xbc6
    .long {ret_small_type}
    .long 0
.Ladd_c_finalizer_gc_info:
    movq 48(%rbp), %r11
    movq 40(%rbp), %r8
    movq 32(%rbp), %rdi
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $56, %rbp
    jmp *%r11

    .globl stg_finalizzeWeakzh
    .type stg_finalizzeWeakzh, @function
stg_finalizzeWeakzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_weak_finalize@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_finalizzeWeakzh, .-stg_finalizzeWeakzh

    .globl stg_deRefWeakzh
    .type stg_deRefWeakzh, @function
stg_deRefWeakzh:
    movq %r13, %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call ghc_rust_weak_deref@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_deRefWeakzh, .-stg_deRefWeakzh
"#,
    weak_bytes = const WEAK_BYTES,
    weak_bias = const (WEAK_BYTES - 8),
    cfinalizer_bytes = const CFINALIZER_BYTES,
    cfinalizer_bias = const (CFINALIZER_BYTES - 8),
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    constr_type = const CONSTR_TYPE,
    options(att_syntax)
);
