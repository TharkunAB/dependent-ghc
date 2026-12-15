#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("CLOSURE_OBJECT_PRIMOPS_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = core::mem::size_of::<usize>();

#[repr(C)]
struct Unpacked {
    info: Ptr,
    bytes: Ptr,
    pointers: Ptr,
}

unsafe extern "C" {
    static g0: Ptr;
    static large_alloc_lim: usize;
    fn heap_view_closureSize(closure: Ptr) -> usize;
    fn ghc_rust_heap_view_closure_ptrs(cap: Ptr, closure: Ptr, words: usize) -> Ptr;
    fn allocateMightFail(cap: Ptr, words: usize) -> Ptr;
    static stg_ARR_WORDS_info: u8;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: Ptr, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

/// Read a boxed Bool value from its closure tag or constructor info table.
///
/// # Safety
/// `closure` must point to a live Bool constructor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_getBool(closure: *mut c_void) -> isize {
    let tag = closure.addr() & TAG_MASK_VALUE;
    if tag != 0 {
        return (tag - 1) as isize;
    }
    unsafe {
        let untagged = closure.cast::<*mut u8>();
        let info = untagged.read();
        (info.sub(INFO_SRT_BACK).cast::<u32>().read() != 0) as isize
    }
}

/// Copy the fields of a constructor into a reserved STG heap object.
///
/// # Safety
///
/// `target` must hold `HEADER_BYTES + arity * WORD_BYTES` writable bytes.
/// The source arrays and `info` must be live throughout the call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_new_con_app_obj(
    target: Ptr,
    info: Ptr,
    literals: Ptr,
    pointers: Ptr,
    _arity: usize,
) -> Ptr {
    unsafe {
        write(target, 0, info);
        let pointer_count = read::<usize>(pointers, MUT_ARRAY_PTRS);
        let literal_words = read::<usize>(literals, ARR_BYTES).div_ceil(WORD_BYTES);
        ptr::copy_nonoverlapping(
            pointers.add(MUT_ARRAY_PAYLOAD),
            target.add(HEADER_BYTES),
            pointer_count * WORD_BYTES,
        );
        ptr::copy_nonoverlapping(
            literals.add(ARR_PAYLOAD),
            target.add(HEADER_BYTES + pointer_count * WORD_BYTES),
            literal_words * WORD_BYTES,
        );
        let constructor_tag = info.sub(INFO_SRT_BACK).cast::<u32>().read() as usize;
        target.map_addr(|address| address | (constructor_tag + 1).min(TAG_MASK_VALUE))
    }
}

/// Copy a closure's raw words and collect its pointer fields.
///
/// # Safety
///
/// `cap` must be current. `closure` must be live and `output` writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_unpack_closure(
    cap: Ptr,
    closure: Ptr,
    output: *mut Unpacked,
) -> usize {
    unsafe {
        let source = closure.map_addr(|address| address & !TAG_MASK_VALUE);
        let info: Ptr = AtomicPtr::from_ptr(source.cast::<Ptr>()).load(Ordering::Acquire);
        let words = heap_view_closureSize(source);
        let Some(data_bytes) = words.checked_mul(WORD_BYTES) else {
            return 0;
        };
        let Some(array_words) = (ARR_HEADER_BYTES / WORD_BYTES).checked_add(words) else {
            return 0;
        };
        let bytes = allocateMightFail(cap, array_words);
        if bytes.is_null() {
            return 0;
        }
        write(bytes, 0, (&raw const stg_ARR_WORDS_info).cast_mut());
        write(bytes, ARR_BYTES, data_bytes);
        ptr::copy_nonoverlapping(source, bytes.add(ARR_PAYLOAD), data_bytes);
        let pointers = ghc_rust_heap_view_closure_ptrs(cap, source, words);
        if pointers.is_null() {
            return 0;
        }
        output.write(Unpacked {
            info: info.wrapping_sub(INFO_STRUCT_BYTES),
            bytes,
            pointers,
        });
        1
    }
}

/// Check whether closure unpacking must collect before allocation.
///
/// # Safety
///
/// `base` must be the current register table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_closure_object_gc_needed(base: Ptr) -> usize {
    unsafe {
        let nursery = read::<Ptr>(base, REG_CURRENT_NURSERY);
        if read::<Ptr>(nursery, NURSERY_LINK).is_null() {
            return 1;
        }
        let generation = AtomicPtr::from_ptr((&raw const g0).cast_mut()).load(Ordering::Relaxed);
        let words = generation.add(GEN_NEW_LARGE_WORDS).cast::<usize>().read();
        let limit =
            AtomicUsize::from_ptr((&raw const large_alloc_lim).cast_mut()).load(Ordering::Relaxed);
        (words >= limit) as usize
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_new_con_app_obj",
    ".hidden ghc_rust_unpack_closure",
    ".hidden ghc_rust_closure_object_gc_needed",
);

// Note [Native closure object GC frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A heap check can collect before either constructor writes its result.
// Save each live source array or BCO in the return frame and restart the
// entry after collection. Closure unpacking checks the nursery first.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_newConAppObjzh
    .type stg_newConAppObjzh, @function
stg_newConAppObjzh:
    leaq {header_bytes}(,%rdi,8), %rax
    movq %r12, %r11
    addq %rax, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lnew_con_gc
    movq %rdi, %r8
    movq %rsi, %rcx
    movq %r14, %rdx
    movq %rbx, %rsi
    leaq 8(%r11), %rdi
    subq $8, %rsp
    call ghc_rust_new_con_app_obj
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lnew_con_gc:
    movq %rax, {hp_alloc}(%r13)
    subq $40, %rbp
    leaq .Lnew_con_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    movq %rdi, 32(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_newConAppObjzh, .-stg_newConAppObjzh

    .balign 8
    .quad 0x244
    .long {ret_small_type}
    .long 0
.Lnew_con_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    movq 24(%rbp), %rsi
    movq 32(%rbp), %rdi
    addq $40, %rbp
    jmp stg_newConAppObjzh

    .globl stg_mkApUpd0zh
    .type stg_mkApUpd0zh, @function
stg_mkApUpd0zh:
    leaq {ap_bytes}(%r12), %rax
    cmpq {hp_lim}(%r13), %rax
    ja .Lnew_ap_gc
    movq %rax, %r12
    leaq -{ap_bias}(%r12), %rax
    movq stg_AP_info@GOTPCREL(%rip), %r11
    movq %r11, (%rax)
    movl $0, {ap_n_args}(%rax)
    movq %rbx, {ap_fun}(%rax)
    movq %rax, %rbx
    jmp *(%rbp)
.Lnew_ap_gc:
    movq %rax, %r12
    movq ${ap_bytes}, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lnew_ap_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_mkApUpd0zh, .-stg_mkApUpd0zh

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lnew_ap_gc_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp stg_mkApUpd0zh

    .globl stg_unpackClosurezh
    .type stg_unpackClosurezh, @function
stg_unpackClosurezh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_closure_object_gc_needed
    addq $8, %rsp
    testq %rax, %rax
    jne .Lunpack_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    subq $40, %rsp
    movq %rsp, %rdx
    call ghc_rust_unpack_closure
    testq %rax, %rax
    je .Lunpack_heap_overflow
    movq (%rsp), %rbx
    movq 8(%rsp), %r14
    movq 16(%rsp), %rsi
    addq $40, %rsp
    jmp *(%rbp)
.Lunpack_heap_overflow:
    addq $40, %rsp
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {heap_overflow}(%r11), %rbx
    jmp stg_raisezh@PLT
.Lunpack_gc:
    movq $0, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lunpack_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_unpackClosurezh, .-stg_unpackClosurezh

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lunpack_gc_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp stg_unpackClosurezh
"#,
    header_bytes = const HEADER_BYTES,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    ap_bytes = const AP_BYTES,
    ap_bias = const AP_BYTES - WORD_BYTES,
    ap_n_args = const AP_N_ARGS,
    ap_fun = const AP_FUN,
    cap_reg_offset = const CAP_REG_OFFSET,
    heap_overflow = const IFACE_HEAP_OVERFLOW,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
