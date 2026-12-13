#![no_std]

use core::ffi::c_void;
use core::ptr::{copy, copy_nonoverlapping, write_bytes};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("ARRAY_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static stg_MUT_ARR_PTRS_DIRTY_info: u8;
    static stg_MUT_ARR_PTRS_FROZEN_DIRTY_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_DIRTY_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY_info: u8;
    static mut nonmoving_write_barrier_enabled: usize;
    fn updateRemembSetPushClosure_(reg: *mut c_void, closure: *mut c_void);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn ghc_rust_publish_shrink(length: *mut usize, new_size: usize, slop: *mut usize, words: usize);
}

#[repr(C)]
struct CasResult {
    success: usize,
    value: *mut c_void,
}

#[inline]
fn nonmoving_barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe {
            AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed)
                != 0
        }
}

#[inline]
unsafe fn payload<const SMALL: bool>(array: *mut u8) -> *mut *mut c_void {
    let header = if SMALL {
        SMALL_ARRAY_HEADER
    } else {
        MUT_ARRAY_HEADER
    };
    array.wrapping_add(header).cast()
}

#[inline]
unsafe fn set_dirty<const SMALL: bool>(array: *mut u8) {
    let info = if SMALL {
        &raw const stg_SMALL_MUT_ARR_PTRS_DIRTY_info
    } else {
        &raw const stg_MUT_ARR_PTRS_DIRTY_info
    };
    unsafe {
        AtomicPtr::from_ptr(array.add(ARRAY_INFO).cast::<*mut c_void>())
            .store(info.cast_mut().cast(), Ordering::Relaxed)
    };
}

#[inline]
unsafe fn visit_old(base: *mut c_void, slots: *mut *mut c_void, count: usize) {
    if nonmoving_barrier_enabled() {
        for i in 0..count {
            let old = unsafe { AtomicPtr::from_ptr(slots.add(i)).load(Ordering::Relaxed) };
            unsafe { updateRemembSetPushClosure_(base, old) };
        }
    }
}

#[inline]
unsafe fn set_cards(array: *mut u8, offset: usize, count: usize) {
    let ptrs = unsafe { array.add(MUT_ARRAY_PTRS).cast::<usize>().read() };
    let cards = unsafe { payload::<false>(array).add(ptrs).cast::<u8>() };
    let first = offset >> CARD_BITS;
    let last = (offset + count - 1) >> CARD_BITS;
    unsafe { write_bytes(cards.add(first), 1, last - first + 1) };
}

// Note [Native pointer-array mutation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Visit old destination pointers before a copy or CAS overwrites them.
// Mark the array dirty and set its cards after a nonempty ordinary copy.
// The small-array layout has no card table.
#[inline]
unsafe fn copy_array<const SMALL: bool, const OVERLAP: bool>(
    src: *mut u8,
    src_off: usize,
    dst: *mut u8,
    dst_off: usize,
    count: usize,
    base: *mut c_void,
) {
    if count == 0 {
        return;
    }
    let src_slots = unsafe { payload::<SMALL>(src).add(src_off) };
    let dst_slots = unsafe { payload::<SMALL>(dst).add(dst_off) };
    unsafe { visit_old(base, dst_slots, count) };
    unsafe { set_dirty::<SMALL>(dst) };
    if OVERLAP && src == dst {
        unsafe { copy(src_slots, dst_slots, count) };
    } else {
        unsafe { copy_nonoverlapping(src_slots, dst_slots, count) };
    }
    if !SMALL {
        unsafe { set_cards(dst, dst_off, count) };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_array(
    src: *mut u8,
    src_off: usize,
    dst: *mut u8,
    dst_off: usize,
    count: usize,
    base: *mut c_void,
) {
    unsafe { copy_array::<false, false>(src, src_off, dst, dst_off, count, base) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_mutable_array(
    src: *mut u8,
    src_off: usize,
    dst: *mut u8,
    dst_off: usize,
    count: usize,
    base: *mut c_void,
) {
    unsafe { copy_array::<false, true>(src, src_off, dst, dst_off, count, base) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_small_array(
    src: *mut u8,
    src_off: usize,
    dst: *mut u8,
    dst_off: usize,
    count: usize,
    base: *mut c_void,
) {
    unsafe { copy_array::<true, false>(src, src_off, dst, dst_off, count, base) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_copy_small_mutable_array(
    src: *mut u8,
    src_off: usize,
    dst: *mut u8,
    dst_off: usize,
    count: usize,
    base: *mut c_void,
) {
    unsafe { copy_array::<true, true>(src, src_off, dst, dst_off, count, base) };
}

#[inline]
unsafe fn cas_array<const SMALL: bool>(
    array: *mut u8,
    index: usize,
    old: *mut c_void,
    new: *mut c_void,
    base: *mut c_void,
) -> CasResult {
    let slot = unsafe { payload::<SMALL>(array).add(index) };
    match unsafe {
        AtomicPtr::from_ptr(slot).compare_exchange(old, new, Ordering::SeqCst, Ordering::SeqCst)
    } {
        Ok(_) => {
            unsafe { set_dirty::<SMALL>(array) };
            if !SMALL {
                unsafe { set_cards(array, index, 1) };
            }
            if nonmoving_barrier_enabled() {
                unsafe { updateRemembSetPushClosure_(base, old) };
            }
            CasResult {
                success: 0,
                value: new,
            }
        }
        Err(actual) => CasResult {
            success: 1,
            value: actual,
        },
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_cas_array(
    array: *mut u8,
    index: usize,
    old: *mut c_void,
    new: *mut c_void,
    base: *mut c_void,
) -> CasResult {
    unsafe { cas_array::<false>(array, index, old, new, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_cas_small_array(
    array: *mut u8,
    index: usize,
    old: *mut c_void,
    new: *mut c_void,
    base: *mut c_void,
) -> CasResult {
    unsafe { cas_array::<true>(array, index, old, new, base) }
}

#[inline]
unsafe fn unsafe_thaw<const SMALL: bool>(array: *mut u8, base: *mut u8) -> *mut u8 {
    let frozen_dirty = if SMALL {
        &raw const stg_SMALL_MUT_ARR_PTRS_FROZEN_DIRTY_info
    } else {
        &raw const stg_MUT_ARR_PTRS_FROZEN_DIRTY_info
    };
    let info = unsafe {
        AtomicPtr::from_ptr(array.add(ARRAY_INFO).cast::<*mut c_void>()).load(Ordering::Relaxed)
    };
    unsafe { set_dirty::<SMALL>(array) };
    if info != frozen_dirty.cast_mut().cast() {
        unsafe { recordClosureMutated(base.wrapping_sub(CAP_REG_OFFSET).cast(), array.cast()) };
    }
    array
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_unsafe_thaw_array(array: *mut u8, base: *mut u8) -> *mut u8 {
    unsafe { unsafe_thaw::<false>(array, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_unsafe_thaw_small_array(array: *mut u8, base: *mut u8) -> *mut u8 {
    unsafe { unsafe_thaw::<true>(array, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_shrink_small_array(
    array: *mut u8,
    new_size: usize,
    base: *mut c_void,
) {
    let length = unsafe { array.add(SMALL_ARRAY_PTRS).cast::<usize>() };
    let old_size = unsafe { length.read() };
    let slots = unsafe { payload::<true>(array) };
    unsafe { visit_old(base, slots.add(new_size), old_size - new_size) };
    unsafe {
        ghc_rust_publish_shrink(
            length,
            new_size,
            slots.add(new_size).cast(),
            old_size - new_size,
        )
    };
}

core::arch::global_asm!(
    ".hidden ghc_rust_copy_array",
    ".hidden ghc_rust_copy_mutable_array",
    ".hidden ghc_rust_copy_small_array",
    ".hidden ghc_rust_copy_small_mutable_array",
    ".hidden ghc_rust_cas_array",
    ".hidden ghc_rust_cas_small_array",
    ".hidden ghc_rust_unsafe_thaw_array",
    ".hidden ghc_rust_unsafe_thaw_small_array",
    ".hidden ghc_rust_shrink_small_array",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro copy_entry name, target
    .globl \name
    .type \name, @function
\name:
    movq %rsi, %rdx
    movq %rdi, %rcx
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %r9
    subq $8, %rsp
    call \target@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size \name, .-\name
    .endm

    copy_entry stg_copyArrayzh, ghc_rust_copy_array
    copy_entry stg_copyMutableArrayzh, ghc_rust_copy_mutable_array
    copy_entry stg_copySmallArrayzh, ghc_rust_copy_small_array
    copy_entry stg_copySmallMutableArrayzh, ghc_rust_copy_small_mutable_array

    .macro cas_entry name, target
    .globl \name
    .type \name, @function
\name:
    movq %rdi, %rcx
    movq %rsi, %rdx
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %r8
    subq $8, %rsp
    call \target@PLT
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size \name, .-\name
    .endm

    cas_entry stg_casArrayzh, ghc_rust_cas_array
    cas_entry stg_casSmallArrayzh, ghc_rust_cas_small_array

    .macro thaw_entry name, target
    .globl \name
    .type \name, @function
\name:
    movq %rbx, %rdi
    movq %r13, %rsi
    subq $8, %rsp
    call \target@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size \name, .-\name
    .endm

    thaw_entry stg_unsafeThawArrayzh, ghc_rust_unsafe_thaw_array
    thaw_entry stg_unsafeThawSmallArrayzh, ghc_rust_unsafe_thaw_small_array

    .globl stg_shrinkSmallMutableArrayzh
    .type stg_shrinkSmallMutableArrayzh, @function
stg_shrinkSmallMutableArrayzh:
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %rdx
    subq $8, %rsp
    call ghc_rust_shrink_small_array@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_shrinkSmallMutableArrayzh, .-stg_shrinkSmallMutableArrayzh
"#,
    options(att_syntax)
);
