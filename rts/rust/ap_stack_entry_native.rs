#![no_std]
#![cfg(not(ghc_rts_profiling))]

#[cfg(ghc_rts_debug)]
use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("AP_STACK_ENTRY_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = size_of::<usize>();

#[repr(C)]
struct EntryResult {
    sp: Ptr,
    fun: Ptr,
}

unsafe extern "C" {
    static stg_AP_STACK_info: u8;
    static stg_WHITEHOLE_info: u8;
    static __stg_EAGER_BLACKHOLE_info: u8;
    static stg_bh_upd_frame_info: u8;
    static mut STK_CHK_ctr: isize;
    static mut ENT_AP_ctr: isize;
    static mut ENT_VIA_NODE_ctr: isize;
    fn restoreStackInvariants(tso: Ptr, sp: Ptr, words: usize);
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosureSize(ap: *mut c_void, words: u32);
}

core::arch::global_asm!(".hidden ghc_rust_ap_stack_enter");

#[inline]
unsafe fn tick(counter: *mut isize) {
    if TICKY_ENABLED != 0 {
        unsafe { counter.write(counter.read().wrapping_add(1)) };
    }
}

// Note [Native AP_STACK entry]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Check the stack before changing the AP_STACK. A failed check must enter
// the original closure after GC. An updateable AP_STACK changes its info to
// WHITEHOLE with an atomic compare-and-swap. It then publishes its owner and
// eager-blackhole info with release stores before it restores the stack.

/// Restore the saved stack and select the next STG action.
///
/// A null `sp` requests stack growth. A null `sp` and non-null `fun`
/// request the WHITEHOLE entry after a lost compare-and-swap.
///
/// # Safety
///
/// `ap`, `sp`, `sp_lim`, and `base` must describe the active STG thread.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_ap_stack_enter(
    ap: Ptr,
    sp: Ptr,
    sp_lim: Ptr,
    base: Ptr,
    update: bool,
) -> EntryResult {
    unsafe {
        tick(&raw mut STK_CHK_ctr);
        let words = ap.add(AP_SIZE).cast::<usize>().read();
        let extra = if update { UPDATE_FRAME_WORDS } else { 0 };
        let required = (words + extra + AP_STACK_SPLIM_WORDS) * WORD_BYTES;
        let next_sp = sp.wrapping_sub(required);
        if (next_sp as usize) < (sp_lim as usize) {
            return EntryResult {
                sp: ptr::null_mut(),
                fun: ptr::null_mut(),
            };
        }

        if update {
            let slot = AtomicPtr::from_ptr(ap.add(AP_INFO).cast());
            if slot
                .compare_exchange(
                    (&raw const stg_AP_STACK_info).cast_mut(),
                    (&raw const stg_WHITEHOLE_info).cast_mut(),
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .is_err()
            {
                return EntryResult {
                    sp: ptr::null_mut(),
                    fun: ap,
                };
            }
            let tso = base.add(REG_CURRENT_TSO).cast::<Ptr>().read();
            AtomicPtr::from_ptr(ap.add(IND_INDIRECTEE).cast()).store(tso, Ordering::Release);
            slot.store(
                (&raw const __stg_EAGER_BLACKHOLE_info).cast_mut(),
                Ordering::Release,
            );

            let frame = sp.wrapping_sub(UPDATE_FRAME_WORDS * WORD_BYTES);
            frame
                .cast::<Ptr>()
                .write((&raw const stg_bh_upd_frame_info).cast_mut());
            frame.add(WORD_BYTES).cast::<Ptr>().write(ap);
        }

        let restored_sp = sp.wrapping_sub((words + extra) * WORD_BYTES);
        tick(&raw mut ENT_AP_ctr);
        ptr::copy_nonoverlapping(ap.add(AP_PAYLOAD), restored_sp, words * WORD_BYTES);
        let tso = base.add(REG_CURRENT_TSO).cast::<Ptr>().read();
        restoreStackInvariants(tso, restored_sp, words);
        tick(&raw mut ENT_VIA_NODE_ctr);
        let fun = ap.add(AP_FUN).cast::<Ptr>().read();

        #[cfg(ghc_rts_debug)]
        if update {
            stg_overwritingClosureSize(ap.cast(), (THUNK_HEADER_WORDS + 2 + words) as u32);
        }

        EntryResult {
            sp: restored_sp,
            fun,
        }
    }
}

// The native STG convention uses R1 in rbx, Sp in rbp, SpLim in r15, and
// BaseReg in r13. The two-pointer helper result returns in rax and rdx.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long {ap_stack_type}
    .long 0
    .globl stg_AP_STACK_info
    .type stg_AP_STACK_info, @function
stg_AP_STACK_info:
    subq $8, %rsp
    movq %rbx, %rdi
    movq %rbp, %rsi
    movq %r15, %rdx
    movq %r13, %rcx
    movl $1, %r8d
    call ghc_rust_ap_stack_enter
    addq $8, %rsp
    testq %rax, %rax
    je .Lap_stack_update_retry
    movq %rax, %rbp
    movq %rdx, %rbx
    jmp stg_ap_0_fast@PLT
.Lap_stack_update_retry:
    testq %rdx, %rdx
    jne .Lap_stack_whitehole
    jmp __stg_gc_enter_1@PLT
.Lap_stack_whitehole:
    jmp stg_WHITEHOLE_info@PLT
    .size stg_AP_STACK_info, .-stg_AP_STACK_info

    .balign 8
    .quad 0
    .long {ap_stack_type}
    .long 0
    .globl stg_AP_STACK_NOUPD_info
    .type stg_AP_STACK_NOUPD_info, @function
stg_AP_STACK_NOUPD_info:
    subq $8, %rsp
    movq %rbx, %rdi
    movq %rbp, %rsi
    movq %r15, %rdx
    movq %r13, %rcx
    xorl %r8d, %r8d
    call ghc_rust_ap_stack_enter
    addq $8, %rsp
    testq %rax, %rax
    je .Lap_stack_noupd_gc
    movq %rax, %rbp
    movq %rdx, %rbx
    jmp stg_ap_0_fast@PLT
.Lap_stack_noupd_gc:
    jmp __stg_gc_enter_1@PLT
    .size stg_AP_STACK_NOUPD_info, .-stg_AP_STACK_NOUPD_info
"#,
    ap_stack_type = const AP_STACK_TYPE,
    options(att_syntax)
);
