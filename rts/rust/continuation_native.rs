#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("CONTINUATION_NATIVE_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = size_of::<usize>();

#[repr(C)]
struct RestoreResult {
    sp: Ptr,
    mask_frame: Ptr,
}

unsafe extern "C" {
    static stg_prompt_frame_info: u8;
    static stg_CONTINUATION_info: u8;
    static stg_unmaskAsyncExceptionszh_ret_info: u8;
    static stg_maskAsyncExceptionszh_ret_info: u8;
    static stg_maskUninterruptiblezh_ret_info: u8;
    static stg_ctoi_t_info: u8;

    fn allocate(cap: Ptr, words: usize) -> Ptr;
    fn dirty_TSO(cap: *mut c_void, tso: Ptr);
    fn dirty_STACK(cap: *mut c_void, stack: Ptr);
    fn threadStackUnderflow(cap: *mut c_void, tso: Ptr) -> usize;
    fn restoreStackInvariants(tso: Ptr, sp: *mut usize, words: usize);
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
unsafe fn frame_info(frame: Ptr) -> Ptr {
    unsafe { AtomicPtr::from_ptr(frame.cast()).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn frame_type(info: Ptr) -> usize {
    unsafe { info.sub(RET_TYPE_BACK).cast::<u32>().read() as usize }
}

#[inline]
unsafe fn frame_words(frame: Ptr, info: Ptr, kind: usize) -> usize {
    unsafe {
        if kind == RET_FUN_FRAME_TYPE {
            RET_FUN_HEADER_WORDS + read::<usize>(frame, RET_FUN_SIZE)
        } else if kind == RET_BIG_FRAME_TYPE {
            let offset = info.sub(RET_LAYOUT_BACK).cast::<i32>().read() as isize;
            1 + info.wrapping_offset(offset).cast::<usize>().read()
        } else if kind == RET_BCO_FRAME_TYPE {
            let bco = read::<Ptr>(frame, WORD_BYTES);
            2 + read::<usize>(bco, BCO_BITMAP)
        } else {
            1 + (read::<usize>(info.sub(RET_LAYOUT_BACK), 0) & BITMAP_SIZE_MASK_VALUE)
        }
    }
}

#[inline]
unsafe fn pop_stack_chunk(cap: Ptr, tso: Ptr) -> Ptr {
    unsafe {
        let stack = read::<Ptr>(tso, TSO_STACKOBJ);
        let size = read::<u32>(stack, STACK_SIZE) as usize;
        let underflow = stack.add(STACK_WORDS + (size - UNDERFLOW_WORDS) * WORD_BYTES);
        write(stack, STACK_SP, underflow);
        threadStackUnderflow(cap.cast(), tso);
        read::<Ptr>(tso, TSO_STACKOBJ)
    }
}

#[inline]
unsafe fn mask_frame_for_flags(flags: u32) -> Ptr {
    if flags & TSO_BLOCKEX_VALUE as u32 == 0 {
        (&raw const stg_unmaskAsyncExceptionszh_ret_info).cast_mut()
    } else if flags & TSO_INTERRUPTIBLE_VALUE as u32 == 0 {
        (&raw const stg_maskUninterruptiblezh_ret_info).cast_mut()
    } else {
        (&raw const stg_maskAsyncExceptionszh_ret_info).cast_mut()
    }
}

// Note [Native continuation capture]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Scan to the matching prompt before changing the stack. Record each chunk
// length and the last mask frame offset in the copied words. Copy the frames
// into a continuation closure, then remove the copied frames and the prompt.
// A STOP, update, or STM frame ends the scan without changing the stack.

/// Capture the stack up to `prompt_tag` and abort to that prompt.
///
/// # Safety
///
/// `cap` must own `tso`. The TSO stack and each frame must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn captureContinuationAndAbort(cap: Ptr, tso: Ptr, prompt_tag: Ptr) -> Ptr {
    unsafe {
        let mut stack = read::<Ptr>(tso, TSO_STACKOBJ);
        let mut frame = read::<Ptr>(stack, STACK_SP);
        let mut total_words = 0usize;
        let mut first_chunk = true;
        let mut first_chunk_words = 0usize;
        let mut last_chunk_words = 0usize;
        let mut full_chunks = 0usize;
        let mut apply_mask_frame = ptr::null_mut::<u8>();
        let mut mask_frame_offset = 0usize;
        let mut seen_ctoi_tuple_frame = false;
        let mut ctoi_tuple_spill_words = 0usize;

        loop {
            let info = frame_info(frame);
            let kind = frame_type(info);
            let chunk_words = (frame.addr() - read::<Ptr>(stack, STACK_SP).addr()) / WORD_BYTES;

            if info == (&raw const stg_prompt_frame_info).cast_mut()
                && read::<Ptr>(frame, PROMPT_FRAME_TAG) == prompt_tag
            {
                total_words += chunk_words;
                if first_chunk {
                    first_chunk_words = chunk_words;
                } else {
                    last_chunk_words = chunk_words;
                }
                break;
            }

            if kind == UNDERFLOW_FRAME_TYPE {
                total_words += chunk_words;
                if first_chunk {
                    first_chunk_words = chunk_words;
                } else {
                    full_chunks += 1;
                }
                stack = read::<Ptr>(frame, UNDERFLOW_NEXT);
                frame = read::<Ptr>(stack, STACK_SP);
                first_chunk = false;
                continue;
            }

            if kind == STOP_FRAME_TYPE
                || kind == UPDATE_FRAME_TYPE
                || kind == ATOM_FRAME_TYPE
                || kind == CATCH_RETRY_FRAME_TYPE
                || kind == CATCH_STM_FRAME_TYPE
            {
                return ptr::null_mut();
            }

            if info == (&raw const stg_unmaskAsyncExceptionszh_ret_info).cast_mut()
                || info == (&raw const stg_maskAsyncExceptionszh_ret_info).cast_mut()
                || info == (&raw const stg_maskUninterruptiblezh_ret_info).cast_mut()
            {
                mask_frame_offset = total_words + chunk_words;
                if apply_mask_frame.is_null() {
                    apply_mask_frame = mask_frame_for_flags(read::<u32>(tso, TSO_FLAGS));
                }
            }

            if info == (&raw const stg_ctoi_t_info).cast_mut() {
                seen_ctoi_tuple_frame = true;
                ctoi_tuple_spill_words = read::<usize>(frame, CTOI_SPILL_WORD * WORD_BYTES);
            }

            frame = frame.add(frame_words(frame, info, kind) * WORD_BYTES);
        }

        dirty_TSO(cap.cast(), tso);
        dirty_STACK(cap.cast(), stack);
        if seen_ctoi_tuple_frame {
            write(tso, TSO_TUPLE_SPILL, ctoi_tuple_spill_words);
        }

        let cont = allocate(cap, CONT_HEADER_WORDS + total_words);
        write(cont, 0, (&raw const stg_CONTINUATION_info).cast_mut());
        write(cont, CONT_APPLY_MASK, apply_mask_frame);
        write(cont, CONT_MASK_OFFSET, mask_frame_offset);
        write(cont, CONT_STACK_SIZE, total_words);

        stack = read::<Ptr>(tso, TSO_STACKOBJ);
        let mut dest = cont.add(CONT_STACK);
        ptr::copy_nonoverlapping(
            read::<Ptr>(stack, STACK_SP),
            dest,
            first_chunk_words * WORD_BYTES,
        );
        dest = dest.add(first_chunk_words * WORD_BYTES);

        if first_chunk {
            write(
                stack,
                STACK_SP,
                read::<Ptr>(stack, STACK_SP).add(first_chunk_words * WORD_BYTES),
            );
        } else {
            stack = pop_stack_chunk(cap, tso);
            for _ in 0..full_chunks {
                let sp = read::<Ptr>(stack, STACK_SP);
                let size = read::<u32>(stack, STACK_SIZE) as usize;
                let words = (stack.add(STACK_WORDS + size * WORD_BYTES).addr() - sp.addr())
                    / WORD_BYTES
                    - UNDERFLOW_WORDS;
                ptr::copy_nonoverlapping(sp, dest, words * WORD_BYTES);
                dest = dest.add(words * WORD_BYTES);
                stack = pop_stack_chunk(cap, tso);
            }
            let sp = read::<Ptr>(stack, STACK_SP);
            ptr::copy_nonoverlapping(sp, dest, last_chunk_words * WORD_BYTES);
            dest = dest.add(last_chunk_words * WORD_BYTES);
            write(stack, STACK_SP, sp.add(last_chunk_words * WORD_BYTES));
        }

        debug_assert_eq!(
            dest.addr(),
            cont.add(CONT_STACK + total_words * WORD_BYTES).addr()
        );
        let prompt_frame = read::<Ptr>(stack, STACK_SP);
        let prompt_info = frame_info(prompt_frame);
        let prompt_kind = frame_type(prompt_info);
        write(
            stack,
            STACK_SP,
            prompt_frame.add(frame_words(prompt_frame, prompt_info, prompt_kind) * WORD_BYTES),
        );
        cont.map_addr(|address| address | 2)
    }
}

/// Restore the captured frames and select a mask return entry, if needed.
///
/// # Safety
///
/// `cont` must point to a continuation. `sp` must have room for its frames.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_restore_continuation(cont: Ptr, sp: Ptr, base: Ptr) -> RestoreResult {
    unsafe {
        let words = read::<usize>(cont, CONT_STACK_SIZE);
        let restored_sp = sp.sub(words * WORD_BYTES);
        ptr::copy_nonoverlapping(cont.add(CONT_STACK), restored_sp, words * WORD_BYTES);
        let tso = read::<Ptr>(base, REG_CURRENT_TSO);
        restoreStackInvariants(tso, restored_sp.cast(), words);

        let apply_mask_frame = read::<Ptr>(cont, CONT_APPLY_MASK);
        if !apply_mask_frame.is_null() {
            let flags = read::<u32>(tso, TSO_FLAGS);
            let offset = read::<usize>(cont, CONT_MASK_OFFSET);
            write(
                restored_sp,
                offset * WORD_BYTES,
                mask_frame_for_flags(flags),
            );
        }
        RestoreResult {
            sp: restored_sp,
            mask_frame: apply_mask_frame,
        }
    }
}

core::arch::global_asm!(".hidden ghc_rust_restore_continuation");

// R1 is rbx, R2 is r14, Sp is rbp, Hp is r12, SpLim is r15, and BaseReg is r13.
// The return-frame headers match the native tables-next-to-code layout.
core::arch::global_asm!(
    r#"
    .section .rodata
.Lprompt_tag_message:
    .asciz "PROMPT_TAG object (%p) entered!"
    .text
    .balign 8
    .quad 0
    .long {prim_type}
    .long 0
    .globl stg_PROMPT_TAG_info
    .type stg_PROMPT_TAG_info, @function
stg_PROMPT_TAG_info:
    leaq .Lprompt_tag_message(%rip), %rdi
    movq %rbx, %rsi
    subq $8, %rsp
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_PROMPT_TAG_info, .-stg_PROMPT_TAG_info

    .globl stg_newPromptTagzh
    .type stg_newPromptTagzh, @function
stg_newPromptTagzh:
    addq $8, %r12
    cmpq {hp_lim}(%r13), %r12
    ja .Lnew_prompt_tag_gc
    movq stg_PROMPT_TAG_info@GOTPCREL(%rip), %rax
    movq %rax, (%r12)
    movq %r12, %rbx
    jmp *(%rbp)
.Lnew_prompt_tag_gc:
    movq $8, {hp_alloc}(%r13)
    leaq stg_newPromptTagzh(%rip), %rbx
    jmp stg_gc_prim@PLT
    .size stg_newPromptTagzh, .-stg_newPromptTagzh

    .balign 8
    .quad 1
    .long {ret_small_type}
    .long 0
    .globl stg_prompt_frame_info
    .type stg_prompt_frame_info, @function
stg_prompt_frame_info:
    addq $16, %rbp
    jmp *(%rbp)
    .size stg_prompt_frame_info, .-stg_prompt_frame_info

    .globl stg_promptzh
    .type stg_promptzh, @function
stg_promptzh:
    leaq -24(%rbp), %rax
    cmpq %r15, %rax
    jb .Lprompt_stack_gc
    movq stg_prompt_frame_info@GOTPCREL(%rip), %rax
    movq %rax, -16(%rbp)
    movq %rbx, -8(%rbp)
    subq $16, %rbp
    movq %r14, %rbx
    jmp stg_ap_v_fast@PLT
.Lprompt_stack_gc:
    subq $24, %rbp
    leaq .Lprompt_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_promptzh, .-stg_promptzh

    .balign 8
    .quad 2
    .long {ret_small_type}
    .long 0
.Lprompt_gc_info:
    movq 8(%rbp), %rbx
    movq 16(%rbp), %r14
    addq $24, %rbp
    jmp stg_promptzh

    .globl stg_control0zh
    .type stg_control0zh, @function
stg_control0zh:
    .globl stg_control0zh_ll
    .type stg_control0zh_ll, @function
stg_control0zh_ll:
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    subq $8, %rsp
    call ghc_rust_save_thread_state@PLT
    addq $8, %rsp

    leaq -{cap_reg_offset}(%r13), %rdi
    movq {current_tso}(%r13), %rsi
    movq %rbx, %rdx
    subq $8, %rsp
    call captureContinuationAndAbort@PLT
    addq $8, %rsp
    movq %rax, %rbx

    movq %r13, %rdi
    subq $40, %rsp
    movq %rsp, %rsi
    call ghc_rust_load_thread_state@PLT
    movq (%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    addq $40, %rsp

    testq %rbx, %rbx
    je .Lcontrol_no_prompt
    movq %rbx, %rax
    andq $-8, %rax
    movq {cont_apply_mask}(%rax), %rcx
    testq %rcx, %rcx
    jne .Lcontrol_with_mask
    subq $16, %rbp
    movq stg_ap_pv_info@GOTPCREL(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, %rbx
    jmp stg_ap_pv_info@PLT
.Lcontrol_with_mask:
    movq {cont_mask_offset}(%rax), %rcx
    movq {cont_stack}(%rax,%rcx,8), %rdx
    subq $24, %rbp
    movq %rdx, (%rbp)
    movq stg_ap_pv_info@GOTPCREL(%rip), %rax
    movq %rax, 8(%rbp)
    movq %rbx, 16(%rbp)
    movq %r14, %rbx
    jmp *%rdx
.Lcontrol_no_prompt:
    movq ghc_hs_iface@GOTPCREL(%rip), %rax
    movq (%rax), %rax
    movq {no_match}(%rax), %rbx
    jmp stg_raisezh@PLT
    .size stg_control0zh_ll, .-stg_control0zh_ll
    .size stg_control0zh, .-stg_control0zh

    .balign 8
    .long 5
    .long 2
    .quad 0x100000000
    .long {continuation_type}
    .long 0
    .globl stg_CONTINUATION_info
    .type stg_CONTINUATION_info, @function
stg_CONTINUATION_info:
    andq $-8, %rbx
    jmp stg_CONTINUATION_apply@PLT
    .size stg_CONTINUATION_info, .-stg_CONTINUATION_info

    .globl stg_CONTINUATION_apply
    .type stg_CONTINUATION_apply, @function
stg_CONTINUATION_apply:
    movq %rbx, %rax
    andq $-8, %rax
    movq {cont_stack_size}(%rax), %rcx
    shlq $3, %rcx
    movq %rbp, %rdx
    subq %rcx, %rdx
    cmpq %r15, %rdx
    jb .Lcontinuation_stack_gc

    movq %rax, %rdi
    movq %rbp, %rsi
    movq %r13, %rdx
    subq $8, %rsp
    call ghc_rust_restore_continuation
    addq $8, %rsp
    movq %rax, %rbp
    testq %rdx, %rdx
    jne .Lcontinuation_with_mask
    movq %r14, %rbx
    jmp stg_ap_v_fast@PLT
.Lcontinuation_with_mask:
    subq $16, %rbp
    movq %rdx, (%rbp)
    movq stg_ap_v_info@GOTPCREL(%rip), %rax
    movq %rax, 8(%rbp)
    movq %r14, %rbx
    jmp *%rdx
.Lcontinuation_stack_gc:
    leaq stg_CONTINUATION_apply(%rip), %rsi
    jmp stg_gc_prim_pp_ll@PLT
    .size stg_CONTINUATION_apply, .-stg_CONTINUATION_apply
"#,
    prim_type = const PRIM_TYPE,
    ret_small_type = const RET_SMALL_TYPE,
    continuation_type = const CONTINUATION_TYPE,
    hp_lim = const REG_HP_LIM,
    hp_alloc = const REG_HP_ALLOC,
    cap_reg_offset = const CAP_REG_OFFSET,
    current_tso = const REG_CURRENT_TSO,
    cont_apply_mask = const CONT_APPLY_MASK,
    cont_mask_offset = const CONT_MASK_OFFSET,
    cont_stack_size = const CONT_STACK_SIZE,
    cont_stack = const CONT_STACK,
    no_match = const IFACE_NO_MATCH,
    options(att_syntax)
);
