#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("COMPACT_PRIMOPS_SIMPLE_LAYOUT_RS"));

type Ptr = *mut u8;

#[repr(C)]
struct BlockAndSize {
    block: Ptr,
    bytes: usize,
}

unsafe extern "C" {
    static g0: Ptr;
    static large_alloc_lim: usize;
}

core::arch::global_asm!(
    ".hidden ghc_rust_compact_gc_needed",
    ".hidden ghc_rust_compact_first_block",
    ".hidden ghc_rust_compact_next_block",
);

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
fn descriptor_for(block: Ptr) -> Ptr {
    let address = block.addr();
    let descriptor = ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT)
        | (address & !MBLOCK_MASK_VALUE);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Native compact block size]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The compact's current nursery block can contain newly copied objects.
// Publish its current Hp to the block descriptor before reporting the size.

/// Report whether a compact operation must collect before it calls C.
///
/// # Safety
///
/// `base` must be the current register table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_gc_needed(base: Ptr) -> usize {
    unsafe {
        let nursery = read_ptr(base, REG_CURRENT_NURSERY);
        if read_ptr(nursery, NURSERY_LINK).is_null() {
            return 1;
        }
        let generation = AtomicPtr::from_ptr((&raw const g0).cast_mut()).load(Ordering::Relaxed);
        let words = generation.add(GEN_NEW_LARGE_WORDS).cast::<usize>().read();
        let limit =
            AtomicUsize::from_ptr((&raw const large_alloc_lim).cast_mut()).load(Ordering::Relaxed);
        (words >= limit) as usize
    }
}

/// Return the compact's first block and its populated byte count.
///
/// # Safety
///
/// `compact` must be a live compact region with valid block descriptors.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_first_block(compact: Ptr) -> BlockAndSize {
    unsafe {
        let nursery = read_ptr(compact, COMPACT_NURSERY);
        let nursery_bd = descriptor_for(nursery);
        let hp = read_ptr(compact, COMPACT_HP);
        nursery_bd.add(BD_FREE).cast::<Ptr>().write(hp);
        let first_bd = descriptor_for(compact);
        let start = read_ptr(first_bd, BD_START);
        let free = read_ptr(first_bd, BD_FREE);
        BlockAndSize {
            block: compact.wrapping_sub(COMPACT_BLOCK_BYTES),
            bytes: free.addr().wrapping_sub(start.addr()),
        }
    }
}

/// Return the next compact block and its populated byte count.
///
/// # Safety
///
/// `block` must be a live compact block owned by `compact`.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_next_block(_compact: Ptr, block: Ptr) -> BlockAndSize {
    unsafe {
        let next = read_ptr(block, COMPACT_BLOCK_NEXT);
        if next.is_null() {
            return BlockAndSize {
                block: ptr::null_mut(),
                bytes: 0,
            };
        }
        let bd = descriptor_for(next);
        let start = read_ptr(bd, BD_START);
        let free = read_ptr(bd, BD_FREE);
        BlockAndSize {
            block: next,
            bytes: free.addr().wrapping_sub(start.addr()),
        }
    }
}

// R1 is rbx and R2 is r14. The GC return frames keep pointer arguments
// live and restart the entry after collection.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_compactSizzezh
    .type stg_compactSizzezh, @function
stg_compactSizzezh:
    movq {compact_total_words}(%rbx), %rbx
    shlq $3, %rbx
    jmp *(%rbp)
    .size stg_compactSizzezh, .-stg_compactSizzezh

    .globl stg_compactContainszh
    .type stg_compactContainszh, @function
stg_compactContainszh:
    movq %rbx, %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call compactContains@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_compactContainszh, .-stg_compactContainszh

    .globl stg_compactContainsAnyzh
    .type stg_compactContainsAnyzh, @function
stg_compactContainsAnyzh:
    xorl %edi, %edi
    movq %rbx, %rsi
    subq $8, %rsp
    call compactContains@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size stg_compactContainsAnyzh, .-stg_compactContainsAnyzh

    .globl stg_compactNewzh
    .type stg_compactNewzh, @function
stg_compactNewzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_compact_gc_needed
    addq $8, %rsp
    testq %rax, %rax
    jne .Lcompact_new_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    call compactNew@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lcompact_new_gc:
    movq $0, {hp_alloc}(%r13)
    subq $16, %rbp
    leaq .Lcompact_new_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_compactNewzh, .-stg_compactNewzh

    .balign 8
    .quad 0x41
    .long {ret_small_type}
    .long 0
.Lcompact_new_gc_info:
    movq 8(%rbp), %rbx
    addq $16, %rbp
    jmp stg_compactNewzh

    .globl stg_compactResizzezh
    .type stg_compactResizzezh, @function
stg_compactResizzezh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_compact_gc_needed
    addq $8, %rsp
    testq %rax, %rax
    jne .Lcompact_resize_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call compactResize@PLT
    addq $8, %rsp
    jmp *(%rbp)
.Lcompact_resize_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lcompact_resize_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_compactResizzezh, .-stg_compactResizzezh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lcompact_resize_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq $24, %rbp
    jmp stg_compactResizzezh

    .globl stg_compactAllocateBlockzh
    .type stg_compactAllocateBlockzh, @function
stg_compactAllocateBlockzh:
    movq %r13, %rdi
    subq $8, %rsp
    call ghc_rust_compact_gc_needed
    addq $8, %rsp
    testq %rax, %rax
    jne .Lcompact_alloc_gc
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    subq $8, %rsp
    call compactAllocateBlock@PLT
    addq $8, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
.Lcompact_alloc_gc:
    movq $0, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .Lcompact_alloc_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_compactAllocateBlockzh, .-stg_compactAllocateBlockzh

    .balign 8
    .quad 0xc2
    .long {ret_small_type}
    .long 0
.Lcompact_alloc_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq $24, %rbp
    jmp stg_compactAllocateBlockzh

    .globl stg_compactGetFirstBlockzh
    .type stg_compactGetFirstBlockzh, @function
stg_compactGetFirstBlockzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_compact_first_block
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_compactGetFirstBlockzh, .-stg_compactGetFirstBlockzh

    .globl stg_compactGetNextBlockzh
    .type stg_compactGetNextBlockzh, @function
stg_compactGetNextBlockzh:
    movq %rbx, %rdi
    movq %r14, %rsi
    subq $8, %rsp
    call ghc_rust_compact_next_block
    addq $8, %rsp
    movq %rax, %rbx
    movq %rdx, %r14
    jmp *(%rbp)
    .size stg_compactGetNextBlockzh, .-stg_compactGetNextBlockzh

    .globl stg_compactFixupPointerszh
    .type stg_compactFixupPointerszh, @function
stg_compactFixupPointerszh:
    leaq {compact_block_bytes}(%rbx), %rdi
    movq %r14, %rsi
    movq %rdi, %rbx
    subq $8, %rsp
    call compactFixupPointers@PLT
    addq $8, %rsp
    movq %rax, %r14
    jmp *(%rbp)
    .size stg_compactFixupPointerszh, .-stg_compactFixupPointerszh
"#,
    compact_total_words = const COMPACT_TOTAL_WORDS,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    compact_block_bytes = const COMPACT_BLOCK_BYTES,
    options(att_syntax)
);
