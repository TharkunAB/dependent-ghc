#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
use core::mem::size_of;
use core::ptr::{self, null_mut};
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("CLONE_STACK_NATIVE_LAYOUT_RS"));

const WORD_BYTES: usize = size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8 && UNDERFLOW_BYTES == 16 && STACK_DATA == 24);

#[repr(C)]
struct CloneStackLayout {
    stack_size_offset: usize,
    dirty_offset: usize,
    sp_offset: usize,
    stack_offset: usize,
    underflow_bytes: usize,
    underflow_info_offset: usize,
    underflow_next_offset: usize,
    underflow_info: [*const c_void; 4],
    check: Option<unsafe extern "C" fn(*const c_void) -> usize>,
}

#[repr(C)]
struct UnderflowResume {
    sp: *mut u8,
    hp: *mut u8,
    sp_lim: *mut u8,
    ret_offset: usize,
}

unsafe extern "C" {
    static stg_stack_underflow_frame_d_info: u8;
    static stg_stack_underflow_frame_v16_info: u8;
    static stg_stack_underflow_frame_v32_info: u8;
    static stg_stack_underflow_frame_v64_info: u8;
    static stg_MSG_CLONE_STACK_info: u8;
    static mut ghc_hs_iface: *mut u8;
    fn ghc_rust_clone_stack(
        cap: *mut c_void,
        stack: *const u8,
        layout: *const CloneStackLayout,
    ) -> *mut u8;
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    fn dirty_STACK(cap: *mut c_void, stack: *mut u8);
    fn rts_unsafeGetMyCapability() -> *mut u8;
    fn deRefStablePtr(handle: *mut c_void) -> *mut u8;
    fn rts_apply(cap: *mut c_void, function: *mut c_void, argument: *mut c_void) -> *mut c_void;
    fn performTryPutMVar(cap: *mut c_void, mvar: *mut c_void, value: *mut c_void) -> bool;
    fn sendMessage(from: *mut c_void, to: *mut u8, message: *mut u8);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read_unaligned() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write_unaligned(value) }
}

fn underflow_infos() -> [*const c_void; 4] {
    [
        (&raw const stg_stack_underflow_frame_d_info).cast(),
        (&raw const stg_stack_underflow_frame_v16_info).cast(),
        (&raw const stg_stack_underflow_frame_v32_info).cast(),
        (&raw const stg_stack_underflow_frame_v64_info).cast(),
    ]
}

/// Copy a stack and each older chunk linked by an underflow frame.
///
/// # Safety
///
/// `cap` must own the source stack. `stack` must remain live during allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cloneStack(cap: *mut u8, stack: *const u8) -> *mut u8 {
    let layout = CloneStackLayout {
        stack_size_offset: STACK_SIZE,
        dirty_offset: STACK_DIRTY,
        sp_offset: STACK_SP,
        stack_offset: STACK_DATA,
        underflow_bytes: UNDERFLOW_BYTES,
        underflow_info_offset: UNDERFLOW_INFO,
        underflow_next_offset: UNDERFLOW_NEXT,
        underflow_info: underflow_infos(),
        check: None,
    };
    unsafe { ghc_rust_clone_stack(cap.cast(), stack, &raw const layout) }
}

/// Move return values to the older stack chunk and reactivate it.
///
/// # Safety
///
/// `cap` owns `tso`. The TSO stack ends in an underflow frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn threadStackUnderflow(cap: *mut u8, tso: *mut u8) -> usize {
    unsafe {
        let old_stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let old_words = read::<u32>(old_stack, STACK_SIZE) as usize;
        let old_data = old_stack.add(STACK_DATA);
        let frame = old_data.add(old_words * WORD_BYTES - UNDERFLOW_BYTES);
        let info = read::<*const c_void>(frame, UNDERFLOW_INFO);
        if !underflow_infos().contains(&info) {
            barf(c"threadStackUnderflow: invalid underflow frame".as_ptr());
        }
        let next = read::<*mut u8>(frame, UNDERFLOW_NEXT);
        let old_sp = read::<*mut u8>(old_stack, STACK_SP);
        let ret_bytes = frame.addr().wrapping_sub(old_sp.addr());
        if next.is_null() || ret_bytes % WORD_BYTES != 0 {
            barf(c"threadStackUnderflow: invalid next stack".as_ptr());
        }
        let ret_words = ret_bytes / WORD_BYTES;
        let next_sp = read::<*mut u8>(next, STACK_SP);
        let next_data = next.add(STACK_DATA);
        if next_sp.addr().wrapping_sub(next_data.addr()) < ret_bytes {
            barf(c"threadStackUnderflow: not enough space for return values".as_ptr());
        }
        write(tso, TSO_STACKOBJ, next);
        if ret_bytes != 0 {
            ptr::copy_nonoverlapping(old_sp, next_sp.sub(ret_bytes), ret_bytes);
        }
        write(old_stack, STACK_SP, old_data.add(old_words * WORD_BYTES));
        let total = read::<u32>(tso, TSO_TOTAL_STACK_SIZE);
        write(
            tso,
            TSO_TOTAL_STACK_SIZE,
            total.wrapping_sub(old_words as u32),
        );
        dirty_STACK(cap.cast(), next);
        write(next, STACK_SP, next_sp.sub(ret_bytes));
        ret_words
    }
}

/// Save and restore STG heap and stack state around a stack underflow.
///
/// # Safety
///
/// `base` is a live register table and `out` points to writable resume data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_underflow_transition(
    base: *mut u8,
    sp: *mut u8,
    hp: *mut u8,
    out: *mut UnderflowResume,
) {
    unsafe {
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        let tso = read::<*mut u8>(base, REG_CURRENT_TSO);
        let old_stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let nursery = read::<*mut u8>(base, REG_CURRENT_NURSERY);
        write(old_stack, STACK_SP, sp);
        let free = hp.add(WORD_BYTES);
        write(nursery, BD_FREE, free);
        let start = read::<*mut u8>(nursery, BD_START);
        let used_bytes = free.addr().wrapping_sub(start.addr());
        let limit = read::<i64>(tso, TSO_ALLOC_LIMIT);
        write(tso, TSO_ALLOC_LIMIT, limit.wrapping_sub(used_bytes as i64));

        let ret_offset = threadStackUnderflow(cap, tso);

        let current_stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let current_sp = read::<*mut u8>(current_stack, STACK_SP);
        let current_nursery = read::<*mut u8>(base, REG_CURRENT_NURSERY);
        let current_free = read::<*mut u8>(current_nursery, BD_FREE);
        let current_start = read::<*mut u8>(current_nursery, BD_START);
        let current_blocks = read::<u32>(current_nursery, BD_BLOCKS) as usize;
        let current_bytes = current_free.addr().wrapping_sub(current_start.addr());
        let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
        write(
            cap,
            CAP_TOTAL_ALLOCATED,
            total.wrapping_add((current_bytes / WORD_BYTES) as u64),
        );
        let limit = read::<i64>(tso, TSO_ALLOC_LIMIT);
        write(
            tso,
            TSO_ALLOC_LIMIT,
            limit.wrapping_add(current_bytes as i64),
        );
        let hp = current_free.sub(WORD_BYTES);
        let hp_lim = current_start.add(current_blocks * BLOCK_BYTES).sub(1);
        write(base, REG_HP_LIM, hp_lim);
        write(base, REG_HP_ALLOC, 0usize);
        out.write(UnderflowResume {
            sp: current_sp,
            hp,
            sp_lim: current_stack.add(STACK_DATA + RESERVED_STACK_WORDS_VALUE * WORD_BYTES),
            ret_offset,
        });
    }
}

/// Queue a clone request on the TSO's current owner.
///
/// # Safety
///
/// `tso` and `mvar` must remain live through message publication.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sendCloneStackMessage(tso: *mut u8, mvar: *mut c_void) {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        let from = rts_unsafeGetMyCapability();
        let message = allocate(from, MSG_WORDS);
        write(message, MSG_TSO, tso);
        write(message, MSG_RESULT, deRefStablePtr(mvar));
        write(message, MSG_LINK, null_mut::<u8>());
        AtomicPtr::from_ptr(message.add(MSG_INFO).cast()).store(
            (&raw const stg_MSG_CLONE_STACK_info).cast_mut(),
            Ordering::Release,
        );
        let to = AtomicPtr::from_ptr(tso.add(TSO_CAP).cast()).load(Ordering::Relaxed);
        sendMessage(from.cast(), to, message);
    }
    #[cfg(not(ghc_rts_threaded))]
    unsafe {
        let _ = (tso, mvar);
        barf(c"Sending CloneStackMessages requires the threaded RTS".as_ptr());
    }
}

/// Execute or forward a clone request on the TSO's current capability.
///
/// # Safety
///
/// `cap` owns its message inbox and `message` remains a live GC root.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn handleCloneStackMessage(cap: *mut u8, message: *mut u8) {
    unsafe {
        let tso = read::<*mut u8>(message, MSG_TSO);
        let owner = AtomicPtr::from_ptr(tso.add(TSO_CAP).cast()).load(Ordering::Relaxed);
        if owner != cap {
            sendMessage(cap.cast(), owner, message);
            return;
        }
        let stack = read::<*mut u8>(tso, TSO_STACKOBJ);
        let cloned = cloneStack(cap, stack);
        let constructor = read::<*mut u8>(ghc_hs_iface, IFACE_STACK_SNAPSHOT);
        let result = rts_apply(cap.cast(), constructor.cast(), cloned.cast());
        let mvar = read::<*mut u8>(message, MSG_RESULT);
        if !performTryPutMVar(cap.cast(), mvar.cast(), result) {
            barf(c"Can't put stack cloning result into MVar".as_ptr());
        }
    }
}

// Note [Native underflow return registers]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Save the STG argument registers before the C ABI transition. The scalar,
// XMM, YMM, and ZMM entries save the register width selected for the frame.
// Restore the registers before jumping to the return frame on the older stack.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 1
    .long {underflow_type}
    .long 0
    .globl stg_stack_underflow_frame_d_info
    .type stg_stack_underflow_frame_d_info, @function
stg_stack_underflow_frame_d_info:
    movsd %xmm1, {d1}(%r13)
    movsd %xmm2, {d2}(%r13)
    movsd %xmm3, {d3}(%r13)
    movsd %xmm4, {d4}(%r13)
    movsd %xmm5, {d5}(%r13)
    movsd %xmm6, {d6}(%r13)
    movq $0, %r10
    jmp .Lunderflow_common

    .balign 8
    .quad 1
    .long {underflow_type}
    .long 0
    .globl stg_stack_underflow_frame_v16_info
    .type stg_stack_underflow_frame_v16_info, @function
stg_stack_underflow_frame_v16_info:
    movdqu %xmm1, {x1}(%r13)
    movdqu %xmm2, {x2}(%r13)
    movdqu %xmm3, {x3}(%r13)
    movdqu %xmm4, {x4}(%r13)
    movdqu %xmm5, {x5}(%r13)
    movdqu %xmm6, {x6}(%r13)
    movq $1, %r10
    jmp .Lunderflow_common

    .balign 8
    .quad 1
    .long {underflow_type}
    .long 0
    .globl stg_stack_underflow_frame_v32_info
    .type stg_stack_underflow_frame_v32_info, @function
stg_stack_underflow_frame_v32_info:
    vmovdqu %ymm1, {y1}(%r13)
    vmovdqu %ymm2, {y2}(%r13)
    vmovdqu %ymm3, {y3}(%r13)
    vmovdqu %ymm4, {y4}(%r13)
    vmovdqu %ymm5, {y5}(%r13)
    vmovdqu %ymm6, {y6}(%r13)
    movq $2, %r10
    jmp .Lunderflow_common

    .balign 8
    .quad 1
    .long {underflow_type}
    .long 0
    .globl stg_stack_underflow_frame_v64_info
    .type stg_stack_underflow_frame_v64_info, @function
stg_stack_underflow_frame_v64_info:
    vmovdqu32 %zmm1, {z1}(%r13)
    vmovdqu32 %zmm2, {z2}(%r13)
    vmovdqu32 %zmm3, {z3}(%r13)
    vmovdqu32 %zmm4, {z4}(%r13)
    vmovdqu32 %zmm5, {z5}(%r13)
    vmovdqu32 %zmm6, {z6}(%r13)
    movq $3, %r10
    jmp .Lunderflow_common

.Lunderflow_common:
    movq %rbx, {r1}(%r13)
    movq %r14, {r2}(%r13)
    movq %rsi, {r3}(%r13)
    movq %rdi, {r4}(%r13)
    movq %r8, {r5}(%r13)
    movq %r9, {r6}(%r13)
    subq $72, %rsp
    movq %r10, (%rsp)
    leaq 8(%rsp), %rcx
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    call ghc_rust_underflow_transition@PLT
    movq (%rsp), %r11
    movq 8(%rsp), %rbp
    movq 16(%rsp), %r12
    movq 24(%rsp), %r15
    movq 32(%rsp), %r10
    addq $72, %rsp
    cmpq $0, %r11
    je .Lunderflow_restore_d
    cmpq $1, %r11
    je .Lunderflow_restore_v16
    cmpq $2, %r11
    je .Lunderflow_restore_v32
    jmp .Lunderflow_restore_v64

.Lunderflow_restore_d:
    movsd {d1}(%r13), %xmm1
    movsd {d2}(%r13), %xmm2
    movsd {d3}(%r13), %xmm3
    movsd {d4}(%r13), %xmm4
    movsd {d5}(%r13), %xmm5
    movsd {d6}(%r13), %xmm6
    jmp .Lunderflow_restore_gp
.Lunderflow_restore_v16:
    movdqu {x1}(%r13), %xmm1
    movdqu {x2}(%r13), %xmm2
    movdqu {x3}(%r13), %xmm3
    movdqu {x4}(%r13), %xmm4
    movdqu {x5}(%r13), %xmm5
    movdqu {x6}(%r13), %xmm6
    jmp .Lunderflow_restore_gp
.Lunderflow_restore_v32:
    vmovdqu {y1}(%r13), %ymm1
    vmovdqu {y2}(%r13), %ymm2
    vmovdqu {y3}(%r13), %ymm3
    vmovdqu {y4}(%r13), %ymm4
    vmovdqu {y5}(%r13), %ymm5
    vmovdqu {y6}(%r13), %ymm6
    jmp .Lunderflow_restore_gp
.Lunderflow_restore_v64:
    vmovdqu32 {z1}(%r13), %zmm1
    vmovdqu32 {z2}(%r13), %zmm2
    vmovdqu32 {z3}(%r13), %zmm3
    vmovdqu32 {z4}(%r13), %zmm4
    vmovdqu32 {z5}(%r13), %zmm5
    vmovdqu32 {z6}(%r13), %zmm6
.Lunderflow_restore_gp:
    movq {r1}(%r13), %rbx
    movq {r2}(%r13), %r14
    movq {r3}(%r13), %rsi
    movq {r4}(%r13), %rdi
    movq {r5}(%r13), %r8
    movq {r6}(%r13), %r9
    jmp *(%rbp,%r10,8)
    "#,
    underflow_type = const UNDERFLOW_FRAME_TYPE,
    r1 = const REG_R1, r2 = const REG_R2, r3 = const REG_R3,
    r4 = const REG_R4, r5 = const REG_R5, r6 = const REG_R6,
    d1 = const REG_D1, d2 = const REG_D2, d3 = const REG_D3,
    d4 = const REG_D4, d5 = const REG_D5, d6 = const REG_D6,
    x1 = const REG_XMM1, x2 = const REG_XMM2, x3 = const REG_XMM3,
    x4 = const REG_XMM4, x5 = const REG_XMM5, x6 = const REG_XMM6,
    y1 = const REG_YMM1, y2 = const REG_YMM2, y3 = const REG_YMM3,
    y4 = const REG_YMM4, y5 = const REG_YMM5, y6 = const REG_YMM6,
    z1 = const REG_ZMM1, z2 = const REG_ZMM2, z3 = const REG_ZMM3,
    z4 = const REG_ZMM4, z5 = const REG_ZMM5, z6 = const REG_ZMM6,
    options(att_syntax)
);
