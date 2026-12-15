#![no_std]

use core::ffi::c_void;
use core::ptr::{copy_nonoverlapping, null_mut, write_bytes};
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("BYTE_ARRAY_PRIMOPS_LAYOUT_RS"));

unsafe extern "C" {
    static g0: *mut u8;
    static large_alloc_lim: usize;
    static RtsFlags: u8;
    fn allocateArrBytes(cap: *mut c_void, bytes: usize, ccs: *mut c_void) -> *mut u8;
    fn allocateArrBytesPinned(
        cap: *mut c_void,
        bytes: usize,
        alignment: usize,
        ccs: *mut c_void,
    ) -> *mut u8;
    fn ghc_rust_publish_shrink(length: *mut usize, new_size: usize, slop: *mut usize, words: usize);
}

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const PINNED_ALIGNMENT: usize = 16;
const RESIZE_UNPINNED: usize = 0;
const RESIZE_PINNED: usize = 1;
const RESIZE_KEEP_PINNEDNESS: usize = 2;
const RESIZE_ALIGNED_PINNED: usize = 3;
const RESIZE_MAKE_ALIGNED_PINNED: usize = 4;

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) };
}

#[inline]
fn descriptor_for(address: *const u8) -> *mut u8 {
    let offset = address.addr() & (MBLOCK_BYTES - 1);
    let descriptor_offset = (offset / BLOCK_BYTES) * BDESCR_BYTES;
    ((address.addr() & !(MBLOCK_BYTES - 1)) + descriptor_offset) as *mut u8
}

#[inline]
fn array_words(bytes: usize) -> Option<usize> {
    let words = (ARR_HEADER / WORD_BYTES).checked_add(bytes.div_ceil(WORD_BYTES))?;
    (words <= isize::MAX as usize / WORD_BYTES).then_some(words)
}

#[inline]
unsafe fn array_bytes(array: *const u8) -> usize {
    unsafe { read(array, ARR_BYTES) }
}

// Note [Native byte-array resize]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Reclaim or extend space only when this capability owns the block and the
// array ends at its free pointer. Otherwise, mark shrink slop or allocate a
// new array. The clone path checks the nursery before it can allocate.

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_byte_array_gc_needed(base: *const u8) -> usize {
    let nursery = unsafe { read::<*mut u8>(base, REG_CURRENT_NURSERY) };
    if unsafe { read::<*mut u8>(nursery, NURSERY_LINK) }.is_null() {
        return 1;
    }
    let new_large = unsafe {
        AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
    };
    (new_large >= unsafe { large_alloc_lim }) as usize
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_new_byte_array(
    base: *mut u8,
    bytes: usize,
    alignment: usize,
) -> *mut u8 {
    let cap = base.wrapping_sub(CAP_REG_OFFSET).cast();
    if alignment == 0 {
        unsafe { allocateArrBytes(cap, bytes, null_mut()) }
    } else {
        unsafe { allocateArrBytesPinned(cap, bytes, alignment, null_mut()) }
    }
}

#[inline]
fn debug_zero_on_gc() -> bool {
    cfg!(ghc_rts_debug) && unsafe { (&raw const RtsFlags).add(FLAGS_ZERO_ON_GC).read() != 0 }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_shrink_byte_array(array: *mut u8, new_size: usize, base: *mut u8) {
    let old_size = unsafe { array_bytes(array) };
    let Some(old_words) = array_words(old_size) else {
        return;
    };
    let Some(new_words) = array_words(new_size) else {
        return;
    };
    if new_words > old_words {
        return;
    }
    let descriptor = descriptor_for(array);
    let old_end = array.wrapping_add(old_words * WORD_BYTES);
    let new_end = array.wrapping_add(new_words * WORD_BYTES);
    let current_alloc = unsafe { read::<*mut u8>(base, REG_CURRENT_ALLOC) };
    let cap = base.wrapping_sub(CAP_REG_OFFSET);
    let pinned_block = unsafe { read::<*mut u8>(cap, CAP_PINNED_BLOCK) };
    let free = unsafe { read::<*mut u8>(descriptor, BD_FREE) };
    let owned_end = free == old_end && (descriptor == current_alloc || descriptor == pinned_block);
    if owned_end {
        unsafe { write(array, ARR_BYTES, new_size) };
        if debug_zero_on_gc() {
            unsafe { write_bytes(new_end, 0xaa, (old_words - new_words) * WORD_BYTES) };
        }
        unsafe { write(descriptor, BD_FREE, new_end) };
    } else {
        unsafe {
            ghc_rust_publish_shrink(
                array.add(ARR_BYTES).cast(),
                new_size,
                new_end.cast(),
                old_words - new_words,
            )
        };
    }
}

#[inline]
unsafe fn pinned(array: *const u8) -> bool {
    let descriptor = descriptor_for(array);
    let flags = unsafe { read::<u16>(descriptor, BD_FLAGS) };
    flags & BF_PINNED_VALUE as u16 != 0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_try_resize_byte_array(
    array: *mut u8,
    new_size: usize,
    alignment: usize,
    mode: usize,
    base: *mut u8,
) -> *mut u8 {
    if mode == RESIZE_MAKE_ALIGNED_PINNED
        && (!unsafe { pinned(array) }
            || alignment == 0
            || (array.addr() + ARR_HEADER) % alignment != 0)
    {
        return null_mut();
    }
    let old_size = unsafe { array_bytes(array) };
    if new_size <= old_size {
        unsafe { ghc_rust_shrink_byte_array(array, new_size, base) };
        return array;
    }
    let Some(old_words) = array_words(old_size) else {
        return null_mut();
    };
    let Some(new_words) = array_words(new_size) else {
        return null_mut();
    };
    let Some(new_bytes) = new_words.checked_mul(WORD_BYTES) else {
        return null_mut();
    };
    let descriptor = descriptor_for(array);
    let current_alloc = unsafe { read::<*mut u8>(base, REG_CURRENT_ALLOC) };
    let cap = base.wrapping_sub(CAP_REG_OFFSET);
    let pinned_block = unsafe { read::<*mut u8>(cap, CAP_PINNED_BLOCK) };
    let free = unsafe { read::<*mut u8>(descriptor, BD_FREE) };
    let start = unsafe { read::<*mut u8>(descriptor, BD_START) };
    let blocks = unsafe { read::<u32>(descriptor, BD_BLOCKS) } as usize;
    let Some(block_bytes) = blocks.checked_mul(BLOCK_BYTES) else {
        return null_mut();
    };
    let Some(block_end) = start.addr().checked_add(block_bytes) else {
        return null_mut();
    };
    let Some(new_end) = array.addr().checked_add(new_bytes) else {
        return null_mut();
    };
    if free == array.wrapping_add(old_words * WORD_BYTES)
        && (descriptor == current_alloc || descriptor == pinned_block)
        && new_end <= block_end
    {
        unsafe { write(descriptor, BD_FREE, new_end as *mut u8) };
        unsafe { write(array, ARR_BYTES, new_size) };
        return array;
    }
    null_mut()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_resize_byte_array_copy(
    array: *mut u8,
    new_size: usize,
    alignment: usize,
    mode: usize,
    base: *mut u8,
) -> *mut u8 {
    let old_size = unsafe { array_bytes(array) };
    let alloc_alignment = match mode {
        RESIZE_UNPINNED => 0,
        RESIZE_PINNED => PINNED_ALIGNMENT,
        RESIZE_KEEP_PINNEDNESS => {
            if unsafe { pinned(array) } {
                PINNED_ALIGNMENT
            } else {
                0
            }
        }
        RESIZE_ALIGNED_PINNED | RESIZE_MAKE_ALIGNED_PINNED => alignment,
        _ => return null_mut(),
    };
    let dst = unsafe { ghc_rust_new_byte_array(base, new_size, alloc_alignment) };
    if dst.is_null() {
        return null_mut();
    }
    let copy_bytes = old_size.min(new_size);
    unsafe { copy_nonoverlapping(array.add(ARR_HEADER), dst.add(ARR_HEADER), copy_bytes) };
    dst
}

core::arch::global_asm!(
    ".hidden ghc_rust_byte_array_gc_needed",
    ".hidden ghc_rust_new_byte_array",
    ".hidden ghc_rust_shrink_byte_array",
    ".hidden ghc_rust_try_resize_byte_array",
    ".hidden ghc_rust_resize_byte_array_copy",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro byte_array_new name, align
    .globl \name
    .type \name, @function
\name:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_byte_array_gc_needed@PLT
    addq $8, %rsp
    testq %rax, %rax
    jne .L\name\()_gc
    movq %r13, %rdi
    movq %rbx, %rsi
    movq \align, %rdx
    subq $8, %rsp
    call ghc_rust_new_byte_array@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Lbyte_array_raise
    movq %rax, %rbx
    jmp *(%rbp)
.L\name\()_gc:
    movq $0, {hp_alloc_offset}(%r13)
    subq $32, %rbp
    leaq .Lbyte_array_new_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq \name(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size \name, .-\name
    .endm

    byte_array_new stg_newByteArrayzh, $0
    byte_array_new stg_newPinnedByteArrayzh, $16
    byte_array_new stg_newAlignedPinnedByteArrayzh, %r14

    .balign 8
    .quad 0x1c3
    .long 30
    .long 0
.Lbyte_array_new_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .globl stg_shrinkMutableByteArrayzh
    .type stg_shrinkMutableByteArrayzh, @function
stg_shrinkMutableByteArrayzh:
    movq %rbx, %rdi
    movq %r14, %rsi
    movq %r13, %rdx
    subq $8, %rsp
    call ghc_rust_shrink_byte_array@PLT
    addq $8, %rsp
    jmp *(%rbp)
    .size stg_shrinkMutableByteArrayzh, .-stg_shrinkMutableByteArrayzh

    .macro byte_array_resize name, mode, align
    .globl \name
    .type \name, @function
\name:
    subq $8, %rsp
    movq %rsi, (%rsp)
    movq %rbx, %rdi
    movq %r14, %rsi
    movq \align, %rdx
    movq $\mode, %rcx
    movq %r13, %r8
    call ghc_rust_try_resize_byte_array@PLT
    movq (%rsp), %rsi
    addq $8, %rsp
    testq %rax, %rax
    jne .L\name\()_done
    subq $8, %rsp
    movq %rsi, (%rsp)
    movq %r13, %rdi
    call ghc_rust_byte_array_gc_needed@PLT
    movq (%rsp), %rsi
    addq $8, %rsp
    testq %rax, %rax
    jne .L\name\()_gc
    subq $8, %rsp
    movq %rsi, (%rsp)
    movq %rbx, %rdi
    movq %r14, %rsi
    movq \align, %rdx
    movq $\mode, %rcx
    movq %r13, %r8
    call ghc_rust_resize_byte_array_copy@PLT
    addq $8, %rsp
    testq %rax, %rax
    je .Lbyte_array_raise
.L\name\()_done:
    movq %rax, %rbx
    jmp *(%rbp)
.L\name\()_gc:
    movq $0, {hp_alloc_offset}(%r13)
    subq $40, %rbp
    leaq .Lbyte_array_resize_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    leaq \name(%rip), %rax
    movq %rax, 32(%rbp)
    jmp stg_gc_noregs@PLT
    .size \name, .-\name
    .endm

    byte_array_resize stg_resizzeMutableByteArrayzh, 0, $0
    byte_array_resize stg_resizzeMutableByteArrayPreferUnpinnedzh, 0, $0
    byte_array_resize stg_resizzeMutableByteArrayPreferPinnedzh, 1, $0
    byte_array_resize stg_resizzeMutableByteArrayKeepPinnednesszh, 2, $0
    byte_array_resize stg_resizzeMutableByteArrayPreferAlignedPinnedzh, 3, (%rsp)
    byte_array_resize stg_resizzeMutableByteArrayMakeAlignedPinnedzh, 4, (%rsp)

    .balign 8
    .quad 0x384
    .long 30
    .long 0
.Lbyte_array_resize_gc_info:
    movq 32(%rbp), %r11
    movq 24(%rbp), %rsi
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $40, %rbp
    jmp *%r11

.Lbyte_array_raise:
    movq ghc_hs_iface@GOTPCREL(%rip), %r11
    movq (%r11), %r11
    movq {heap_overflow_offset}(%r11), %rbx
    jmp stg_raisezh@PLT
"#,
    hp_alloc_offset = const REG_HP_ALLOC,
    heap_overflow_offset = const IFACE_HEAP_OVERFLOW,
    options(att_syntax)
);
