#![no_std]

#[cfg(ghc_rts_debug)]
use core::ffi::c_char;
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("UPDATE_FRAME_LAYOUT_RS"));

unsafe extern "C" {
    static stg_BLACKHOLE_info: u8;
    static mut nonmoving_write_barrier_enabled: usize;
    fn updateRemembSetPushThunk_(reg: *mut c_void, thunk: *mut c_void);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn checkBlockingQueues(cap: *mut c_void, tso: *mut c_void);
    fn updateThunk(cap: *mut c_void, tso: *mut c_void, thunk: *mut c_void, value: *mut c_void);
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosure(closure: *mut c_void);
    #[cfg(ghc_rts_debug)]
    fn sbarf(message: *const c_char, ...) -> !;
}

core::arch::global_asm!(
    ".hidden ghc_rust_update_with_indirection",
    ".hidden ghc_rust_marked_update",
);

#[inline]
unsafe fn indirectee(thunk: *mut u8) -> *mut AtomicPtr<u8> {
    unsafe { thunk.add(INDIRECTEE).cast() }
}

#[inline]
unsafe fn descriptor(thunk: *mut u8) -> *mut u8 {
    let address = thunk.addr();
    let mblock_mask = (1usize << MBLOCK_SHIFT) - 1;
    let block_mask = (1usize << BLOCK_SHIFT) - 1;
    let index = (address & mblock_mask & !block_mask) >> (BLOCK_SHIFT - BDESCR_SHIFT);
    ptr::with_exposed_provenance_mut((address & !mblock_mask) | index)
}

#[inline]
unsafe fn capability(base: *mut u8) -> *mut c_void {
    base.wrapping_sub(CAP_REG_OFFSET).cast()
}

#[cfg(ghc_rts_debug)]
#[inline]
unsafe fn check_hp_alloc(base: *mut u8) {
    if unsafe { base.add(REG_HP_ALLOC).cast::<usize>().read() } != 0 {
        unsafe { sbarf(c"update frame with pending heap allocation".as_ptr()) };
    }
}

// Note [Native update ordering]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// An old-generation thunk enters the mutable list before the new pointer is
// published. The indirectee and info stores use release ordering. A reader
// of a marked blackhole uses an acquire load of the indirectee.

/// Publish an indirection after evaluation of an updateable thunk.
///
/// # Safety
///
/// `base` must point to a live register table, `thunk` to a heap thunk, and
/// `value` to a live result. The caller must own the update frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_update_with_indirection(
    base: *mut u8,
    thunk: *mut u8,
    value: *mut u8,
) {
    unsafe {
        #[cfg(ghc_rts_debug)]
        check_hp_alloc(base);

        let bd = descriptor(thunk);
        let generation = bd.add(BD_GEN_NO).cast::<u16>().read();
        if generation != 0 {
            if cfg!(ghc_rts_threaded)
                && AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled)
                    .load(Ordering::Relaxed)
                    != 0
            {
                updateRemembSetPushThunk_(base.cast(), thunk.cast());
            }
            recordClosureMutated(capability(base), thunk.cast());
        }

        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(thunk.cast());

        (*indirectee(thunk)).store(value, Ordering::Release);
        AtomicPtr::from_ptr(thunk.add(CLOSURE_INFO).cast())
            .store(&raw const stg_BLACKHOLE_info as *mut u8, Ordering::Release);
    }
}

/// Resolve one marked blackhole update and select its result.
///
/// # Safety
///
/// `base`, `thunk`, and `value` must satisfy the update-frame contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_marked_update(
    base: *mut u8,
    thunk: *mut u8,
    value: *mut u8,
) -> *mut u8 {
    unsafe {
        #[cfg(ghc_rts_debug)]
        check_hp_alloc(base);

        let cap = capability(base);
        let tso = base.add(REG_CURRENT_TSO).cast::<*mut c_void>().read();
        let current = (*indirectee(thunk)).load(Ordering::Acquire);
        if current.addr() & 7 != 0 {
            checkBlockingQueues(cap, tso);
            return current;
        }
        if current.cast::<c_void>() == tso {
            ghc_rust_update_with_indirection(base, thunk, value);
        } else {
            updateThunk(cap, tso, thunk.cast(), value.cast());
        }
        value
    }
}

// The return entries use R1 in rbx, Sp in rbp, and BaseReg in r13.
// The 16-byte prefixes match the native UPDATE_FRAME info tables.
#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 1
    .long 33
    .long 0
    .globl stg_upd_frame_info
    .type stg_upd_frame_info, @function
stg_upd_frame_info:
    subq $8, %rsp
    movq %r13, %rdi
    movq {updatee}(%rbp), %rsi
    movq %rbx, %rdx
    call ghc_rust_update_with_indirection
    addq $8, %rsp
    addq $16, %rbp
    jmp *(%rbp)
    .size stg_upd_frame_info, .-stg_upd_frame_info

    .balign 8
    .quad 1
    .long 33
    .long 0
    .globl stg_marked_upd_frame_info
    .type stg_marked_upd_frame_info, @function
stg_marked_upd_frame_info:
    subq $8, %rsp
    movq %r13, %rdi
    movq {updatee}(%rbp), %rsi
    movq %rbx, %rdx
    call ghc_rust_marked_update
    addq $8, %rsp
    movq %rax, %rbx
    addq $16, %rbp
    jmp *(%rbp)
    .size stg_marked_upd_frame_info, .-stg_marked_upd_frame_info

    .balign 8
    .quad 1
    .long 33
    .long 0
    .globl stg_bh_upd_frame_info
    .type stg_bh_upd_frame_info, @function
stg_bh_upd_frame_info:
    jmp stg_marked_upd_frame_info
    .size stg_bh_upd_frame_info, .-stg_bh_upd_frame_info
"#,
    updatee = const UPDATEE,
    options(att_syntax)
);
