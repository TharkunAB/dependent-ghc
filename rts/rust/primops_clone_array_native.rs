#![no_std]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::copy_nonoverlapping;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("CLONE_ARRAY_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static stg_MUT_ARR_PTRS_FROZEN_CLEAN_info: u8;
    static stg_MUT_ARR_PTRS_DIRTY_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info: u8;
    static stg_SMALL_MUT_ARR_PTRS_DIRTY_info: u8;
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn exitHeapOverflow() -> !;
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

// Note [Clone-array GC frame]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Save the source pointer in a RET_SMALL frame before a nursery check yields.
// Save the offset, count, and restart entry as nonpointer words in that frame.
// The collector can update the source pointer before the entry restarts.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clone_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { read_ptr(base, REG_CURRENT_NURSERY) };
    if unsafe { read_ptr(nursery, NURSERY_LINK) }.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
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
fn checked_add(a: usize, b: usize) -> usize {
    match a.checked_add(b) {
        Some(sum) => sum,
        None => unsafe { exitHeapOverflow() },
    }
}

#[inline]
unsafe fn clone_array<const SMALL: bool, const FROZEN: bool>(
    src: *mut u8,
    offset: usize,
    count: usize,
    base: *mut u8,
) -> *mut u8 {
    let word = size_of::<usize>();
    let header = if SMALL {
        SMALL_ARRAY_HEADER
    } else {
        MUT_ARRAY_HEADER
    };
    let card_words = if SMALL {
        0
    } else {
        let card_bytes = checked_add(count, (1 << CARD_BITS) - 1) >> CARD_BITS;
        checked_add(card_bytes, word - 1) / word
    };
    let size = checked_add(count, card_words);
    let words = checked_add(header / word, size);
    if words > isize::MAX as usize / word {
        unsafe { exitHeapOverflow() };
    }
    let cap = base.wrapping_sub(CAP_REG_OFFSET).cast();
    let dst = unsafe { allocate(cap, words) };
    if dst.is_null() {
        unsafe { exitHeapOverflow() };
    }
    let info = match (SMALL, FROZEN) {
        (false, true) => &raw const stg_MUT_ARR_PTRS_FROZEN_CLEAN_info,
        (false, false) => &raw const stg_MUT_ARR_PTRS_DIRTY_info,
        (true, true) => &raw const stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info,
        (true, false) => &raw const stg_SMALL_MUT_ARR_PTRS_DIRTY_info,
    };
    unsafe {
        AtomicPtr::from_ptr(dst.cast::<*mut c_void>())
            .store(info.cast_mut().cast(), Ordering::Relaxed);
        if SMALL {
            dst.add(SMALL_ARRAY_PTRS).cast::<usize>().write(count);
        } else {
            dst.add(MUT_ARRAY_PTRS).cast::<usize>().write(count);
            dst.add(MUT_ARRAY_SIZE).cast::<usize>().write(size);
        }
        copy_nonoverlapping(
            payload::<SMALL>(src).add(offset),
            payload::<SMALL>(dst),
            count,
        );
    }
    dst
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clone_array_frozen(
    src: *mut u8,
    offset: usize,
    count: usize,
    base: *mut u8,
) -> *mut u8 {
    unsafe { clone_array::<false, true>(src, offset, count, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clone_array_mutable(
    src: *mut u8,
    offset: usize,
    count: usize,
    base: *mut u8,
) -> *mut u8 {
    unsafe { clone_array::<false, false>(src, offset, count, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clone_small_array_frozen(
    src: *mut u8,
    offset: usize,
    count: usize,
    base: *mut u8,
) -> *mut u8 {
    unsafe { clone_array::<true, true>(src, offset, count, base) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_clone_small_array_mutable(
    src: *mut u8,
    offset: usize,
    count: usize,
    base: *mut u8,
) -> *mut u8 {
    unsafe { clone_array::<true, false>(src, offset, count, base) }
}

core::arch::global_asm!(
    ".hidden ghc_rust_clone_gc_needed",
    ".hidden ghc_rust_clone_array_frozen",
    ".hidden ghc_rust_clone_array_mutable",
    ".hidden ghc_rust_clone_small_array_frozen",
    ".hidden ghc_rust_clone_small_array_mutable",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .section .rodata
.Lsmall_frozen_message:
    .asciz "SMALL_MUT_ARR_PTRS_FROZEN_CLEAN object (%p) entered!"
    .text
    .balign 8
    .quad 0
    .long {small_frozen_tag}
    .long 0
    .globl stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info
    .type stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info, @object
stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info:
    leaq .Lsmall_frozen_message(%rip), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info, .-stg_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN_info

    .macro clone_entry name, helper
    .globl \name
    .type \name, @function
\name:
    subq $8, %rsp
    movq %rsi, (%rsp)
    movq %r13, %rdi
    call ghc_rust_clone_gc_needed@PLT
    movq (%rsp), %rsi
    addq $8, %rsp
    testq %rax, %rax
    jne .L\name\()_gc
    movq %rsi, %rdx
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %rcx
    subq $8, %rsp
    call \helper@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.L\name\()_gc:
    movq $0, {hp_alloc_offset}(%r13)
    subq $40, %rbp
    leaq .Lclone_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    leaq \name(%rip), %rax
    movq %rax, 32(%rbp)
    jmp stg_gc_noregs@PLT
    .size \name, .-\name
    .endm

    clone_entry stg_cloneArrayzh, ghc_rust_clone_array_frozen
    clone_entry stg_cloneMutableArrayzh, ghc_rust_clone_array_mutable
    clone_entry stg_freezzeArrayzh, ghc_rust_clone_array_frozen
    clone_entry stg_thawArrayzh, ghc_rust_clone_array_mutable
    clone_entry stg_cloneSmallArrayzh, ghc_rust_clone_small_array_frozen
    clone_entry stg_cloneSmallMutableArrayzh, ghc_rust_clone_small_array_mutable
    clone_entry stg_freezzeSmallArrayzh, ghc_rust_clone_small_array_frozen
    clone_entry stg_thawSmallArrayzh, ghc_rust_clone_small_array_mutable

    .balign 8
    .quad 0x384
    .long 30
    .long 0
.Lclone_gc_info:
    movq 32(%rbp), %r11
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $40, %rbp
    jmp *%r11
"#,
    small_frozen_tag = const TAG_SMALL_MUT_ARR_PTRS_FROZEN_CLEAN,
    hp_alloc_offset = const REG_HP_ALLOC,
    options(att_syntax)
);
