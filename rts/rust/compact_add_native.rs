#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("COMPACT_ADD_NATIVE_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = core::mem::size_of::<usize>();

#[repr(C)]
struct Step {
    status: usize,
    source: Ptr,
    target: Ptr,
    count: usize,
    offset: usize,
}

unsafe extern "C" {
    static g0: Ptr;
    static large_alloc_lim: usize;
    static ghc_hs_iface: Ptr;
    fn shouldCompact(compact: Ptr, object: Ptr) -> usize;
    fn allocateForCompact(cap: Ptr, compact: Ptr, words: usize) -> Ptr;
    fn insertCompactHash(cap: Ptr, compact: Ptr, object: Ptr, copy: Ptr);
    fn lookupHashTable(table: Ptr, key: usize) -> Ptr;
    fn allocHashTable() -> Ptr;
    fn freeHashTable(table: Ptr, free_data: Option<unsafe extern "C" fn(Ptr)>);
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_debug)]
    fn verifyCompact(compact: Ptr);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: Ptr, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
unsafe fn info_type(info: *const u8) -> usize {
    unsafe { info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize }
}

#[inline]
unsafe fn copy_allocation(cap: Ptr, compact: Ptr, source: Ptr, words: usize, tag: usize) -> Ptr {
    unsafe {
        let hp = read::<Ptr>(compact, COMPACT_HP);
        let limit = read::<Ptr>(compact, COMPACT_HP_LIM);
        let end = hp.wrapping_add(words * WORD_BYTES);
        let target = if end.addr() <= limit.addr() {
            write(compact, COMPACT_HP, end);
            hp
        } else {
            allocateForCompact(cap, compact, words)
        };
        if !read::<Ptr>(compact, COMPACT_HASH).is_null() {
            insertCompactHash(
                cap,
                compact,
                source,
                target.map_addr(|address| address | tag),
            );
        }
        target
    }
}

#[inline]
unsafe fn check_hash(compact: Ptr, source: Ptr, destination: Ptr) -> bool {
    unsafe {
        let hash = read::<Ptr>(compact, COMPACT_HASH);
        if hash.is_null() {
            return false;
        }
        let cached = lookupHashTable(hash, source.addr());
        if cached.is_null() {
            return false;
        }
        destination.cast::<Ptr>().write(cached);
        true
    }
}

/// Report whether a compact-copy step must collect before it calls C.
///
/// # Safety
///
/// `base` must be the current register table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_add_gc_needed(base: Ptr) -> usize {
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

/// Start a sharing-preserving compact operation.
///
/// # Safety
///
/// `compact` must be live and must not have a hash table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_add_begin_sharing(compact: Ptr) {
    unsafe {
        write(compact, COMPACT_HASH, allocHashTable());
    }
}

/// Finish a compact operation and release its temporary hash table.
///
/// # Safety
///
/// `compact` must be live. `sharing` must match the begin operation.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_add_finish(compact: Ptr, sharing: usize) {
    unsafe {
        if sharing != 0 {
            freeHashTable(read::<Ptr>(compact, COMPACT_HASH), None);
            write(compact, COMPACT_HASH, ptr::null_mut::<u8>());
        }
        #[cfg(ghc_rts_debug)]
        verifyCompact(compact);
    }
}

// Note [Compact copy return frames]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A source closure can move during GC. Keep it in an STG return frame while
// evaluating a thunk or copying children. The destination is in the compact
// region and does not move. The frame restores the source after collection.
// The completion frame keeps the compact region live until it reads the result.

/// Copy one closure or report the STG action needed to finish its copy.
///
/// # Safety
///
/// `cap` must be the current capability. `compact`, `object`, and `destination`
/// must be live. The caller must keep both heap pointers in an STG GC frame.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_compact_add_step(
    cap: Ptr,
    compact: Ptr,
    mut object: Ptr,
    destination: Ptr,
    step: *mut Step,
) {
    unsafe {
        *step = Step {
            status: 0,
            source: ptr::null_mut(),
            target: ptr::null_mut(),
            count: 0,
            offset: 0,
        };
        loop {
            let tag = object.addr() & TAG_MASK_VALUE;
            let source = object.map_addr(|address| address & !TAG_MASK_VALUE);
            let info = read::<Ptr>(source, 0);
            let ty = info_type(info);

            if (THUNK..=THUNK_SELECTOR).contains(&ty)
                || ty == AP
                || ty == AP_STACK
                || ty == BLACKHOLE
            {
                (*step).status = 1;
                (*step).source = source;
                (*step).target = info;
                return;
            }
            if ty == IND || ty == IND_STATIC {
                object =
                    AtomicPtr::from_ptr(source.add(IND_INDIRECTEE).cast()).load(Ordering::Acquire);
                continue;
            }
            if (MVAR_CLEAN..=COMPACT_NFDATA).contains(&ty)
                && ty != ARR_WORDS
                && ty != MUT_ARR_PTRS_FROZEN_DIRTY
                && ty != MUT_ARR_PTRS_FROZEN_CLEAN
                && ty != SMALL_MUT_ARR_PTRS_FROZEN_DIRTY
                && ty != SMALL_MUT_ARR_PTRS_FROZEN_CLEAN
            {
                (*step).status = 3;
                (*step).target = read::<Ptr>(ghc_hs_iface, IFACE_CANNOT_COMPACT_MUTABLE);
                return;
            }
            if (FUN..=FUN_STATIC).contains(&ty) || ty == BCO || ty == PAP || ty == CONTINUATION {
                (*step).status = 3;
                (*step).target = read::<Ptr>(ghc_hs_iface, IFACE_CANNOT_COMPACT_FUNCTION);
                return;
            }

            if ty == ARR_WORDS {
                let should = shouldCompact(compact, source);
                if should == SHOULD_IN_CNF {
                    destination.cast::<Ptr>().write(source);
                    return;
                }
                if should == SHOULD_PINNED {
                    (*step).status = 3;
                    (*step).target = read::<Ptr>(ghc_hs_iface, IFACE_CANNOT_COMPACT_PINNED);
                    return;
                }
                if check_hash(compact, source, destination) {
                    return;
                }
                let bytes = ARR_HEADER_BYTES + read::<usize>(source, ARR_BYTES);
                let words = bytes.div_ceil(WORD_BYTES);
                let target = copy_allocation(cap, compact, source, words, tag);
                destination.cast::<Ptr>().write(target);
                ptr::copy_nonoverlapping(source, target, bytes);
                return;
            }

            if ty == MUT_ARR_PTRS_FROZEN_DIRTY || ty == MUT_ARR_PTRS_FROZEN_CLEAN {
                if shouldCompact(compact, source) == SHOULD_IN_CNF {
                    destination.cast::<Ptr>().write(source);
                    return;
                }
                if check_hash(compact, source, destination) {
                    return;
                }
                let count = read::<usize>(source, MUT_ARRAY_PTRS);
                let bytes =
                    MUT_ARRAY_HEADER_BYTES + read::<usize>(source, MUT_ARRAY_SIZE) * WORD_BYTES;
                let target = copy_allocation(cap, compact, source, bytes / WORD_BYTES, tag);
                destination
                    .cast::<Ptr>()
                    .write(target.map_addr(|address| address | tag));
                ptr::copy_nonoverlapping(source, target, MUT_ARRAY_HEADER_BYTES);
                let cards = MUT_ARRAY_HEADER_BYTES + count * WORD_BYTES;
                ptr::copy_nonoverlapping(source.add(cards), target.add(cards), bytes - cards);
                (*step).status = 2;
                (*step).source = source;
                (*step).target = target;
                (*step).count = count;
                (*step).offset = MUT_ARRAY_HEADER_BYTES;
                return;
            }

            if ty == SMALL_MUT_ARR_PTRS_FROZEN_DIRTY || ty == SMALL_MUT_ARR_PTRS_FROZEN_CLEAN {
                if shouldCompact(compact, source) == SHOULD_IN_CNF {
                    destination.cast::<Ptr>().write(source);
                    return;
                }
                if check_hash(compact, source, destination) {
                    return;
                }
                let count = read::<usize>(source, SMALL_ARRAY_PTRS);
                let bytes = SMALL_ARRAY_HEADER_BYTES + count * WORD_BYTES;
                let target = copy_allocation(cap, compact, source, bytes / WORD_BYTES, tag);
                destination
                    .cast::<Ptr>()
                    .write(target.map_addr(|address| address | tag));
                ptr::copy_nonoverlapping(source, target, SMALL_ARRAY_HEADER_BYTES);
                (*step).status = 2;
                (*step).source = source;
                (*step).target = target;
                (*step).count = count;
                (*step).offset = SMALL_ARRAY_HEADER_BYTES;
                return;
            }

            if (CONSTR..=CONSTR_NOCAF).contains(&ty) {
                let should = shouldCompact(compact, source);
                if should == SHOULD_IN_CNF
                    || ((ty == CONSTR_NOCAF || ty == CONSTR_0_1 || ty == CONSTR_0_2)
                        && should == SHOULD_STATIC)
                {
                    destination.cast::<Ptr>().write(object);
                    return;
                }
                if check_hash(compact, source, destination) {
                    return;
                }
                let count = info.sub(INFO_PTRS_BACK).cast::<u32>().read() as usize;
                let nonpointers = info.sub(INFO_NPTRS_BACK).cast::<u32>().read() as usize;
                let words = HEADER_BYTES / WORD_BYTES + count + nonpointers;
                let target = copy_allocation(cap, compact, source, words, tag);
                destination
                    .cast::<Ptr>()
                    .write(target.map_addr(|address| address | tag));
                ptr::copy_nonoverlapping(source, target, HEADER_BYTES);
                let nonpointer_offset = HEADER_BYTES + count * WORD_BYTES;
                ptr::copy_nonoverlapping(
                    source.add(nonpointer_offset),
                    target.add(nonpointer_offset),
                    nonpointers * WORD_BYTES,
                );
                (*step).status = 2;
                (*step).source = source;
                (*step).target = target;
                (*step).count = count;
                (*step).offset = HEADER_BYTES;
                return;
            }

            barf(c"stg_compactAddWorkerzh: unexpected closure type".as_ptr());
        }
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_compact_add_gc_needed",
    ".hidden ghc_rust_compact_add_begin_sharing",
    ".hidden ghc_rust_compact_add_finish",
    ".hidden ghc_rust_compact_add_step",
);

// R1 is rbx, R2 is r14, and R3 is rsi. Each return frame describes its
// pointer fields to the moving GC. The parent frame holds the source while
// a child is copied. Its last child is entered without another parent frame.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_compactAddzh
    .type stg_compactAddzh, @function
stg_compactAddzh:
    subq $16, %rbp
    leaq .Lcompact_add_done_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    leaq {compact_result}(%rbx), %rsi
    jmp stg_compactAddWorkerzh
    .size stg_compactAddzh, .-stg_compactAddzh

    .globl stg_compactAddWithSharingzh
    .type stg_compactAddWithSharingzh, @function
stg_compactAddWithSharingzh:
    movq %rbx, %rdi
    subq $8, %rsp
    call ghc_rust_compact_add_begin_sharing
    addq $8, %rsp
    subq $16, %rbp
    leaq .Lcompact_add_sharing_done_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    leaq {compact_result}(%rbx), %rsi
    jmp stg_compactAddWorkerzh
    .size stg_compactAddWithSharingzh, .-stg_compactAddWithSharingzh

    .balign 8
    .quad 0x1
    .long {ret_small_type}
    .long 0
.Lcompact_add_done_info:
    movq 8(%rbp), %rbx
    movq %rbx, %rdi
    xorl %esi, %esi
    subq $8, %rsp
    call ghc_rust_compact_add_finish
    addq $8, %rsp
    movq 8(%rbp), %r11
    movq {compact_result}(%r11), %rbx
    addq $16, %rbp
    jmp *(%rbp)

    .balign 8
    .quad 0x1
    .long {ret_small_type}
    .long 0
.Lcompact_add_sharing_done_info:
    movq 8(%rbp), %rbx
    movq %rbx, %rdi
    movl $1, %esi
    subq $8, %rsp
    call ghc_rust_compact_add_finish
    addq $8, %rsp
    movq 8(%rbp), %r11
    movq {compact_result}(%r11), %rbx
    addq $16, %rbp
    jmp *(%rbp)

    .globl stg_compactAddWorkerzh
    .type stg_compactAddWorkerzh, @function
stg_compactAddWorkerzh:
    leaq -64(%rbp), %rax
    cmpq %r15, %rax
    jb .Lcompact_add_gc
    subq $8, %rsp
    movq %rsi, (%rsp)
    movq %r13, %rdi
    call ghc_rust_compact_add_gc_needed
    movq (%rsp), %rsi
    addq $8, %rsp
    testq %rax, %rax
    jne .Lcompact_add_gc

    subq $56, %rsp
    movq %rsi, 48(%rsp)
    leaq -{cap_reg_offset}(%r13), %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    movq 48(%rsp), %rcx
    movq %rsp, %r8
    call ghc_rust_compact_add_step
    movq (%rsp), %rax
    cmpq $1, %rax
    je .Lcompact_add_eval
    cmpq $2, %rax
    je .Lcompact_add_children
    cmpq $3, %rax
    je .Lcompact_add_raise
    addq $56, %rsp
    jmp *(%rbp)

.Lcompact_add_eval:
    movq 8(%rsp), %r14
    movq 16(%rsp), %r11
    movq 48(%rsp), %rsi
    addq $56, %rsp
    subq $24, %rbp
    leaq .Lcompact_add_eval_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %rsi, 16(%rbp)
    movq %r14, %rbx
    jmp *%r11

.Lcompact_add_children:
    movq 24(%rsp), %rax
    testq %rax, %rax
    je .Lcompact_add_no_children
    movq 8(%rsp), %r14
    movq 16(%rsp), %r11
    movq 32(%rsp), %rcx
    addq $56, %rsp
    subq $56, %rbp
    leaq .Lcompact_add_parent_info(%rip), %rdx
    movq %rdx, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %r11, 24(%rbp)
    movq %rax, 32(%rbp)
    movq %rcx, 40(%rbp)
    movq $0, 48(%rbp)
    jmp .Lcompact_add_parent_info
.Lcompact_add_no_children:
    addq $56, %rsp
    jmp *(%rbp)

.Lcompact_add_raise:
    movq 16(%rsp), %rbx
    addq $56, %rsp
    jmp stg_raisezh@PLT

.Lcompact_add_gc:
    movq $0, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Lcompact_add_gc_info(%rip), %r11
    movq %r11, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    movq %rsi, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_compactAddWorkerzh, .-stg_compactAddWorkerzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lcompact_add_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    movq 24(%rbp), %rsi
    addq $32, %rbp
    jmp stg_compactAddWorkerzh

    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.Lcompact_add_eval_info:
    movq %rbx, %r14
    movq 8(%rbp), %rbx
    movq 16(%rbp), %rsi
    addq $24, %rbp
    jmp stg_compactAddWorkerzh

    .balign 8
    .quad 0xf06
    .long {ret_small_type}
    .long 0
.Lcompact_add_parent_info:
    movq 48(%rbp), %rax
    cmpq 32(%rbp), %rax
    jae .Lcompact_add_parent_done
    leaq 1(%rax), %rcx
    movq %rcx, 48(%rbp)
    movq 40(%rbp), %rcx
    leaq (%rcx,%rax,8), %rcx
    movq 16(%rbp), %r11
    movq (%r11,%rcx), %r14
    movq 24(%rbp), %rsi
    addq %rcx, %rsi
    movq 8(%rbp), %rbx
    leaq 1(%rax), %rax
    cmpq 32(%rbp), %rax
    jne .Lcompact_add_parent_next
    addq $56, %rbp
.Lcompact_add_parent_next:
    jmp stg_compactAddWorkerzh
.Lcompact_add_parent_done:
    addq $56, %rbp
    jmp *(%rbp)
"#,
    compact_result = const COMPACT_RESULT,
    cap_reg_offset = const CAP_REG_OFFSET,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
