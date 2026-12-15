#![no_std]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering, fence};

include!(env!("BLACKHOLE_ENTRY_LAYOUT_RS"));

#[repr(C)]
struct BlackholeResult {
    value: *mut u8,
    action: usize,
}

unsafe extern "C" {
    static stg_IND_info: u8;
    static stg_TSO_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    static stg_MSG_BLACKHOLE_info: u8;
    static stg_WHITEHOLE_info: u8;
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    fn messageBlackHole(cap: *mut c_void, msg: *mut c_void) -> u32;
    fn sched_yield() -> i32;
}

core::arch::global_asm!(".hidden ghc_rust_blackhole_entry",);

#[cfg(ghc_rts_threaded)]
core::arch::global_asm!(".hidden ghc_rust_whitehole_wait");

#[inline]
unsafe fn read_ptr(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

#[inline]
unsafe fn load_info(closure: *mut u8, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast()).load(order) }
}

// Note [Blackhole entry result]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The helper selects the next STG action after it calls C ABI services.
// A tagged indirectee returns to the current frame. An untagged value
// uses the zero-argument entry path. That path returns evaluated closures
// and enters unevaluated closures. A queued message blocks the current TSO.

/// Select the next STG action for a blackhole.
///
/// # Safety
///
/// `base` must be the active register table. `node` must be a live blackhole.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_blackhole_entry(base: *mut u8, node: *mut u8) -> BlackholeResult {
    unsafe {
        let cap = base.wrapping_sub(CAP_REG_OFFSET).cast();
        loop {
            // The info acquire pairs with the release store in the update path.
            let _ = load_info(node, Ordering::Acquire);
            let p: *mut u8 =
                AtomicPtr::from_ptr(node.add(INDIRECTEE).cast()).load(Ordering::Acquire);
            if p.addr() & 7 != 0 {
                return BlackholeResult {
                    value: p,
                    action: 0,
                };
            }

            let info = load_info(p, Ordering::Relaxed);
            if info == ptr::addr_of!(stg_IND_info).cast_mut() {
                continue;
            }
            if info != ptr::addr_of!(stg_TSO_info).cast_mut()
                && info != ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info).cast_mut()
                && info != ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).cast_mut()
            {
                return BlackholeResult {
                    value: p,
                    action: 1,
                };
            }

            let msg = allocate(cap, MSG_WORDS);
            let tso = read_ptr(base, REG_CURRENT_TSO);
            write_ptr(msg, MSG_TSO, tso);
            write_ptr(msg, MSG_BH, node);
            write_ptr(
                msg,
                MSG_LINK,
                ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut(),
            );
            write_ptr(
                msg,
                MSG_INFO,
                ptr::addr_of!(stg_MSG_BLACKHOLE_info).cast_mut(),
            );

            // messageBlackHole publishes the initialized message if it blocks.
            if messageBlackHole(cap, msg.cast()) == 0 {
                continue;
            }
            write_ptr(tso, TSO_BLOCK_INFO_BH, msg);
            AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
                .store(BLOCKED_ON_BLACKHOLE as u32, Ordering::Release);
            return BlackholeResult {
                value: node,
                action: 2,
            };
        }
    }
}

/// Wait for a whitehole owner to publish the next info table.
///
/// # Safety
///
/// `node` must be a live whitehole. The owner must eventually unlock it.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_whitehole_wait(node: *mut u8) -> *mut u8 {
    unsafe {
        let mut spins = 0;
        loop {
            let info = load_info(node, Ordering::Relaxed);
            if info != ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                fence(Ordering::Acquire);
                return info;
            }
            spins += 1;
            if spins == SPIN_COUNT_RTS {
                spins = 0;
                sched_yield();
            } else {
                core::hint::spin_loop();
            }
        }
    }
}

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
}

// R1 is rbx, Sp is rbp, and BaseReg is r13 on native x86-64.
// The metadata prefixes match StgMiscClosures.cmm with tables next to code.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 1
    .long 27
    .long 0
    .globl stg_IND_info
    .type stg_IND_info, @function
stg_IND_info:
    movq {indirectee}(%rbx), %rbx
    andq $-8, %rbx
    jmp *(%rbx)
    .size stg_IND_info, .-stg_IND_info

    .balign 8
    .quad 1
    .long 38
    .long 0
    .globl stg_BLACKHOLE_info
    .type stg_BLACKHOLE_info, @function
stg_BLACKHOLE_info:
    subq $8, %rsp
    movq %r13, %rdi
    movq %rbx, %rsi
    call ghc_rust_blackhole_entry
    addq $8, %rsp
    movq %rax, %rbx
    testq %rdx, %rdx
    je .Lbh_return
    cmpq $1, %rdx
    je .Lbh_enter
    jmp stg_block_blackhole
.Lbh_return:
    jmp *(%rbp)
.Lbh_enter:
    jmp stg_ap_0_fast@PLT
    .size stg_BLACKHOLE_info, .-stg_BLACKHOLE_info

    .balign 8
    .quad 1
    .long 38
    .long 0
    .globl stg_CAF_BLACKHOLE_info
    .type stg_CAF_BLACKHOLE_info, @function
stg_CAF_BLACKHOLE_info:
    jmp stg_BLACKHOLE_info
    .size stg_CAF_BLACKHOLE_info, .-stg_CAF_BLACKHOLE_info

    .balign 8
    .quad 1
    .long 38
    .long 0
    .globl __stg_EAGER_BLACKHOLE_info
    .type __stg_EAGER_BLACKHOLE_info, @function
__stg_EAGER_BLACKHOLE_info:
    jmp stg_BLACKHOLE_info
    .size __stg_EAGER_BLACKHOLE_info, .-__stg_EAGER_BLACKHOLE_info

    .globl stg_block_blackhole
    .type stg_block_blackhole, @function
stg_block_blackhole:
    subq $16, %rbp
    leaq stg_enter_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq {reg_current_tso}(%r13), %rax
    movw ${thread_run_ghc}, {tso_what_next}(%rax)
    movq ${thread_blocked}, {reg_ret}(%r13)
    movq %r13, %rbx
    jmp stg_returnToSched
    .size stg_block_blackhole, .-stg_block_blackhole

    .balign 8
    .quad 0
    .long 52
    .long 0
    .globl stg_TSO_info
    .type stg_TSO_info, @function
stg_TSO_info:
    subq $8, %rsp
    leaq .Lentered_tso(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_TSO_info, .-stg_TSO_info

    .balign 8
    .quad 3
    .long 50
    .long 0
    .globl stg_MSG_BLACKHOLE_info
    .type stg_MSG_BLACKHOLE_info, @function
stg_MSG_BLACKHOLE_info:
    subq $8, %rsp
    leaq .Lentered_msg_bh(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_BLACKHOLE_info, .-stg_MSG_BLACKHOLE_info

    .section .rodata
.Lentered_tso:
    .asciz "TSO object (%p) entered!"
.Lentered_msg_bh:
    .asciz "MSG_BLACKHOLE object (%p) entered!"
"#,
    indirectee = const INDIRECTEE,
    reg_current_tso = const REG_CURRENT_TSO,
    tso_what_next = const TSO_WHAT_NEXT,
    thread_run_ghc = const THREAD_RUN_GHC,
    thread_blocked = const THREAD_BLOCKED,
    reg_ret = const REG_RET,
    options(att_syntax)
);

#[cfg(ghc_rts_threaded)]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long 58
    .long 0
    .globl stg_WHITEHOLE_info
    .type stg_WHITEHOLE_info, @function
stg_WHITEHOLE_info:
    subq $8, %rsp
    movq %rbx, %rdi
    call ghc_rust_whitehole_wait
    addq $8, %rsp
    jmp *%rax
    .size stg_WHITEHOLE_info, .-stg_WHITEHOLE_info
"#,
    options(att_syntax)
);

#[cfg(not(ghc_rts_threaded))]
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 0
    .long 58
    .long 0
    .globl stg_WHITEHOLE_info
    .type stg_WHITEHOLE_info, @function
stg_WHITEHOLE_info:
    subq $8, %rsp
    leaq .Lentered_whitehole(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_WHITEHOLE_info, .-stg_WHITEHOLE_info

    .section .rodata
.Lentered_whitehole:
    .asciz "WHITEHOLE object (%p) entered!"
"#,
    options(att_syntax)
);
