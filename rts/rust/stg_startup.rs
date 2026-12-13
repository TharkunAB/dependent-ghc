#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::sync::atomic::{AtomicPtr, AtomicU16, Ordering};

include!(env!("STARTUP_LAYOUT_RS"));

#[repr(C)]
struct LoadedState {
    sp: *mut u8,
    hp: *mut u8,
    sp_lim: *mut u8,
    entry: *mut u8,
}

const _: () = assert!(size_of::<LoadedState>() == 4 * size_of::<usize>());

unsafe extern "C" {
    fn threadPaused(capability: *mut c_void, tso: *mut c_void);
    fn sbarf(message: *const c_char, ...) -> !;
    static stg_dead_thread_info: u8;
    #[cfg(ghc_rts_profiling)]
    static CCS_SYSTEM: u8;
    #[cfg(ghc_rts_profiling)]
    static mut era: u32;
    #[cfg(ghc_rts_profiling)]
    static mut user_era: usize;
}

core::arch::global_asm!(
    ".hidden ghc_rust_load_thread_state",
    ".hidden ghc_rust_save_thread_state",
    ".hidden ghc_rust_thread_finished",
    ".hidden ghc_rust_stop_thread",
    ".hidden ghc_rust_tso_stack_bytes",
);

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_tso_stack_bytes(tso: *const u8) -> usize {
    unsafe { tso.add(TSO_TOTAL_STACK_WORDS).cast::<u32>().read() as usize * size_of::<usize>() }
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

// Note [STG state at the Rust boundary]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The assembly entries pass BaseReg, Sp, and Hp in C ABI argument registers.
// Rust reads the selected RTS way's offsets from StartupConstants.c.
// The entry restores STG registers only after the Rust helper returns.

/// Load a TSO's saved state for the next STG entry.
///
/// # Safety
///
/// `base` must point to a valid register table and `out` must be writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_load_thread_state(base: *mut u8, out: *mut LoadedState) {
    unsafe {
        let tso = read_ptr(base, REG_CURRENT_TSO);
        let stack = read_ptr(tso, TSO_STACK);
        let sp = read_ptr(stack, STACK_SP);
        let sp_lim = stack.add(STACK_WORDS + STACK_RESERVED_BYTES);
        base.add(REG_HP_ALLOC).cast::<usize>().write(0);

        let nursery = read_ptr(base, REG_CURRENT_NURSERY);
        let start = read_ptr(nursery, NURSERY_START);
        let free = read_ptr(nursery, NURSERY_FREE);
        let hp = free.wrapping_sub(size_of::<usize>());
        let blocks = nursery.add(NURSERY_BLOCKS).cast::<u32>().read() as usize;
        let hp_lim = start.wrapping_add(blocks << BLOCK_SHIFT).wrapping_sub(1);
        write_ptr(base, REG_HP_LIM, hp_lim);

        let used = free.addr().wrapping_sub(start.addr());
        let limit = tso.add(TSO_ALLOC_LIMIT).cast::<i64>();
        limit.write(limit.read().wrapping_add(used as i64));

        #[cfg(ghc_rts_profiling)]
        write_ptr(base, REG_CCCS, read_ptr(tso, TSO_CCCS));

        #[cfg(ghc_rts_debug)]
        if hp.is_null()
            || sp.is_null()
            || sp_lim.is_null()
            || sp.addr() < stack.addr() + STACK_WORDS
        {
            sbarf(c"invalid STG thread state".as_ptr());
        }

        out.write(LoadedState {
            sp,
            hp,
            sp_lim,
            entry: read_ptr(sp, 0),
        });
    }
}

/// Save STG registers before returning to the scheduler.
///
/// # Safety
///
/// `base` must point to a valid register table. `sp` and `hp` must be the
/// live STG stack and heap pointers for its current TSO.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_save_thread_state(
    base: *mut u8,
    sp: *mut u8,
    hp: *mut u8,
    pause: c_int,
) {
    unsafe {
        let tso = read_ptr(base, REG_CURRENT_TSO);
        let stack = read_ptr(tso, TSO_STACK);
        write_ptr(stack, STACK_SP, sp);

        let nursery = read_ptr(base, REG_CURRENT_NURSERY);
        let free = hp.wrapping_add(size_of::<usize>());
        write_ptr(nursery, NURSERY_FREE, free);
        let start = read_ptr(nursery, NURSERY_START);
        let used = free.addr().wrapping_sub(start.addr());
        let limit = tso.add(TSO_ALLOC_LIMIT).cast::<i64>();
        limit.write(limit.read().wrapping_sub(used as i64));

        #[cfg(ghc_rts_profiling)]
        write_ptr(tso, TSO_CCCS, read_ptr(base, REG_CCCS));

        if pause != 0 {
            threadPaused(base.wrapping_sub(CAP_REG_OFFSET).cast(), tso.cast());
        }
    }
}

/// Set the scheduler return code after an STG thread finishes.
///
/// # Safety
///
/// `base` must point to a writable register table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_thread_finished(base: *mut u8) {
    unsafe { base.add(REG_RET).cast::<usize>().write(THREAD_FINISHED) }
}

/// Replace the stop frame with a completed-thread frame.
///
/// # Safety
///
/// `base` must point to the running TSO's register table. `sp` must point
/// to the new dead-thread frame. `hp` and `result` are live STG registers.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stop_thread(
    base: *mut u8,
    sp: *mut u8,
    hp: *mut u8,
    result: *mut u8,
) {
    unsafe {
        AtomicPtr::from_ptr(sp.add(STOP_INFO).cast::<*mut u8>()).store(
            (&raw const stg_dead_thread_info).cast_mut(),
            Ordering::Relaxed,
        );
        #[cfg(ghc_rts_profiling)]
        {
            write_ptr(sp, STOP_CCS, (&raw const CCS_SYSTEM).cast_mut());
            let current_era = core::ptr::read_volatile(&raw const era) as usize;
            let current_user_era = core::ptr::read_volatile(&raw const user_era);
            sp.add(STOP_LDV)
                .cast::<usize>()
                .write((current_era << 30) | current_user_era);
        }
        write_ptr(sp, STOP_RESULT, result);

        let tso = read_ptr(base, REG_CURRENT_TSO);
        AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
            .store(THREAD_COMPLETE as u16, Ordering::Relaxed);
        ghc_rust_save_thread_state(base, sp, hp, 0);
        ghc_rust_thread_finished(base);
    }
}

/// Stop after a failed STG alignment check.
#[unsafe(export_name = "stg_badAlignment_entry")]
pub extern "C" fn bad_alignment() -> ! {
    unsafe { sbarf(c"stg_badAlignment_entry".as_ptr()) }
}

// The exported entries use the STG register convention. Each veneer calls
// Rust with C ABI alignment, then restores the required STG registers.
core::arch::global_asm!(
    r#"
    .text
    .globl stg_returnToStackTop
    .type stg_returnToStackTop, @function
stg_returnToStackTop:
    subq $40, %rsp
    movq %r13, %rdi
    movq %rsp, %rsi
    call ghc_rust_load_thread_state
    movq 0(%rsp), %rbp
    movq 8(%rsp), %r12
    movq 16(%rsp), %r15
    movq 24(%rsp), %rax
    addq $40, %rsp
    jmp *%rax
    .size stg_returnToStackTop, .-stg_returnToStackTop

    .globl stg_returnToSched
    .type stg_returnToSched, @function
stg_returnToSched:
    subq $8, %rsp
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    movl $1, %ecx
    call ghc_rust_save_thread_state
    addq $8, %rsp
    jmp StgReturn
    .size stg_returnToSched, .-stg_returnToSched

    .globl stg_returnToSchedNotPaused
    .type stg_returnToSchedNotPaused, @function
stg_returnToSchedNotPaused:
    subq $8, %rsp
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    xorl %ecx, %ecx
    call ghc_rust_save_thread_state
    addq $8, %rsp
    jmp StgReturn
    .size stg_returnToSchedNotPaused, .-stg_returnToSchedNotPaused

    .globl stg_returnToSchedButFirst
    .type stg_returnToSchedButFirst, @function
stg_returnToSchedButFirst:
    pushq %rsi
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    movl $1, %ecx
    call ghc_rust_save_thread_state
    popq %rsi
    jmp *%r14
    .size stg_returnToSchedButFirst, .-stg_returnToSchedButFirst

    .globl stg_threadFinished
    .type stg_threadFinished, @function
stg_threadFinished:
    subq $8, %rsp
    movq %r13, %rdi
    call ghc_rust_thread_finished
    addq $8, %rsp
    movq %r13, %rbx
    jmp StgReturn
    .size stg_threadFinished, .-stg_threadFinished
"#,
    options(att_syntax)
);

// Note [Naive forceIO entry]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~
// The return-frame tables precede their entry code under tables-next-to-code.
// Profiling adds two header words. The profiling Cmm path sends forceIO to
// stg_ap_0_fast. Use that path for the normal way too. It handles ENTER
// without a second copy of the optimized closure-type switch.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad {stop_bitmap}
    .long {stop_type}
    .long 0
    .globl stg_stop_thread_info
    .type stg_stop_thread_info, @object
stg_stop_thread_info:
    subq ${stop_delta}, %rbp
    subq $8, %rsp
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    movq %rbx, %rcx
    call ghc_rust_stop_thread
    addq $8, %rsp
    movq %r13, %rbx
    jmp StgReturn
    .size stg_stop_thread_info, .-stg_stop_thread_info

    .balign 8
    .quad 0
    .long {ret_type}
    .long 0
    .globl stg_forceIO_info
    .type stg_forceIO_info, @object
stg_forceIO_info:
    addq $8, %rbp
    jmp stg_ap_0_fast
    .size stg_forceIO_info, .-stg_forceIO_info
"#,
    stop_bitmap = const STOP_BITMAP,
    stop_type = const STOP_FRAME_TYPE,
    stop_delta = const STOP_TO_DEAD_BYTES,
    ret_type = const RET_SMALL_TYPE,
    options(att_syntax)
);

#[cfg(ghc_rts_profiling)]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .quad 0
    .quad {stop_bitmap}
    .long {stop_type}
    .long 0
    .globl stg_stop_thread_info
    .type stg_stop_thread_info, @object
stg_stop_thread_info:
    subq ${stop_delta}, %rbp
    subq $8, %rsp
    movq %r13, %rdi
    movq %rbp, %rsi
    movq %r12, %rdx
    movq %rbx, %rcx
    call ghc_rust_stop_thread
    addq $8, %rsp
    movq %r13, %rbx
    jmp StgReturn
    .size stg_stop_thread_info, .-stg_stop_thread_info

    .balign 8
    .quad 0
    .quad 0
    .quad 0
    .long {ret_type}
    .long 0
    .globl stg_forceIO_info
    .type stg_forceIO_info, @object
stg_forceIO_info:
    addq $8, %rbp
    jmp stg_ap_0_fast
    .size stg_forceIO_info, .-stg_forceIO_info
"#,
    stop_bitmap = const STOP_BITMAP,
    stop_type = const STOP_FRAME_TYPE,
    stop_delta = const STOP_TO_DEAD_BYTES,
    ret_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
