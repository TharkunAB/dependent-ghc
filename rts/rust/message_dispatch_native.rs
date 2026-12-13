#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("MESSAGE_DISPATCH_LAYOUT_RS"));

unsafe extern "C" {
    static stg_MSG_THROWTO_info: u8;
    static stg_MSG_BLACKHOLE_info: u8;
    static stg_MSG_TRY_WAKEUP_info: u8;
    static stg_MSG_NULL_info: u8;
    static stg_MSG_CLONE_STACK_info: u8;
    static stg_MSG_UPD_TSO_FLAG_info: u8;
    static stg_IND_info: u8;
    static stg_WHITEHOLE_info: u8;
    static n_capabilities: u32;
    static mut nonmoving_write_barrier_enabled: usize;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn sched_yield() -> c_int;
    fn pbarf(format: *const c_char, pointer: *mut c_void) -> !;
    fn releaseCapability_(cap: *mut c_void, always_wakeup: bool);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushMessageThrowTo(cap: *mut c_void, message: *mut c_void);
    fn tryWakeupThread(cap: *mut c_void, tso: *mut c_void);
    fn messageBlackHole(cap: *mut c_void, message: *mut c_void) -> u32;
    fn throwToMsg(cap: *mut c_void, message: *mut c_void) -> u32;
    fn handleCloneStackMessage(cap: *mut c_void, message: *mut c_void);
    fn updThreadFlag(cap: *mut c_void, tso: *mut c_void, flag: u32, set: c_int);
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosure(closure: *mut c_void);
}

#[inline]
unsafe fn read_ptr(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { base.add(offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn write_ptr(base: *mut u8, offset: usize, value: *mut u8) {
    unsafe { base.add(offset).cast::<*mut u8>().write(value) }
}

#[inline]
unsafe fn load_ptr(base: *mut u8, offset: usize, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).load(order) }
}

#[inline]
unsafe fn store_ptr(base: *mut u8, offset: usize, value: *mut u8, order: Ordering) {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()).store(value, order) }
}

#[inline]
unsafe fn lock_closure(closure: *mut u8) -> *mut u8 {
    unsafe {
        let info = AtomicPtr::from_ptr(closure.add(CLOSURE_INFO).cast());
        if AtomicU32::from_ptr(ptr::addr_of!(n_capabilities).cast_mut()).load(Ordering::Relaxed)
            == 1
        {
            return info.load(Ordering::Relaxed);
        }
        loop {
            for _ in 0..SPIN_COUNT_RTS {
                let previous = info.swap(
                    ptr::addr_of!(stg_WHITEHOLE_info).cast_mut(),
                    Ordering::SeqCst,
                );
                if previous != ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                    return previous;
                }
                core::hint::spin_loop();
            }
            sched_yield();
        }
    }
}

#[inline]
unsafe fn done_with_throwto(cap: *mut c_void, message: *mut u8) {
    unsafe {
        if AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed)
            != 0
        {
            updateRemembSetPushMessageThrowTo(cap, message.cast());
        }
        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(message.cast());
        store_ptr(
            message,
            CLOSURE_INFO,
            ptr::addr_of!(stg_MSG_NULL_info).cast_mut(),
            Ordering::Release,
        );
    }
}

// Note [Native message publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The target capability lock protects its inbox and running-task state.
// Publish the message before waking an idle capability or interrupting a
// running one. The receiver detaches the inbox under the same lock.

/// Send a message to another capability.
///
/// # Safety
///
/// `from`, `to`, and `message` must be live. The caller must own `from`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sendMessage(from: *mut c_void, to: *mut u8, message: *mut u8) {
    unsafe {
        let lock = to.add(CAP_LOCK).cast();
        if pthread_mutex_lock(lock) != 0 {
            pbarf(
                c"sendMessage: cannot lock capability %p".as_ptr(),
                to.cast(),
            );
        }

        #[cfg(ghc_rts_debug)]
        {
            let info = load_ptr(message, CLOSURE_INFO, Ordering::Relaxed);
            if info != ptr::addr_of!(stg_MSG_THROWTO_info).cast_mut()
                && info != ptr::addr_of!(stg_MSG_BLACKHOLE_info).cast_mut()
                && info != ptr::addr_of!(stg_MSG_TRY_WAKEUP_info).cast_mut()
                && info != ptr::addr_of!(stg_IND_info).cast_mut()
                && info != ptr::addr_of!(stg_WHITEHOLE_info).cast_mut()
                && info != ptr::addr_of!(stg_MSG_CLONE_STACK_info).cast_mut()
                && info != ptr::addr_of!(stg_MSG_UPD_TSO_FLAG_info).cast_mut()
            {
                pbarf(c"sendMessage: %p".as_ptr(), info.cast());
            }
        }

        write_ptr(message, MSG_LINK, read_ptr(to, CAP_INBOX));
        store_ptr(to, CAP_INBOX, message, Ordering::Relaxed);
        recordClosureMutated(from, message.cast());

        if read_ptr(to, CAP_RUNNING_TASK).is_null() {
            releaseCapability_(to.cast(), true);
        } else {
            store_ptr(to, CAP_HP_LIM, ptr::null_mut(), Ordering::Relaxed);
            AtomicI32::from_ptr(to.add(CAP_INTERRUPT).cast()).store(1, Ordering::Relaxed);
        }
        if pthread_mutex_unlock(lock) != 0 {
            pbarf(
                c"sendMessage: cannot unlock capability %p".as_ptr(),
                to.cast(),
            );
        }
    }
}

// Note [Message receiver ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The inbox carries requests, not authority to change a TSO. Each handler
// checks the TSO's current capability before it changes thread state.

/// Execute one message detached from this capability's inbox.
///
/// # Safety
///
/// `cap` must own the detached inbox. `message` must remain live while its
/// handler executes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn executeMessage(cap: *mut c_void, message: *mut u8) {
    unsafe {
        loop {
            let info = load_ptr(message, CLOSURE_INFO, Ordering::Acquire);
            if info == ptr::addr_of!(stg_MSG_TRY_WAKEUP_info).cast_mut() {
                tryWakeupThread(cap, read_ptr(message, MSG_WAKEUP_TSO).cast());
                return;
            }
            if info == ptr::addr_of!(stg_MSG_THROWTO_info).cast_mut() {
                let locked_info = lock_closure(message);
                if locked_info != ptr::addr_of!(stg_MSG_THROWTO_info).cast_mut() {
                    store_ptr(message, CLOSURE_INFO, locked_info, Ordering::Release);
                    continue;
                }
                match throwToMsg(cap, message.cast()) {
                    result if result == THROWTO_SUCCESS_RTS as u32 => {
                        let source = read_ptr(message, MSG_THROWTO_SOURCE);
                        done_with_throwto(cap, message);
                        tryWakeupThread(cap, source.cast());
                    }
                    result if result == THROWTO_BLOCKED_RTS as u32 => {
                        store_ptr(
                            message,
                            CLOSURE_INFO,
                            ptr::addr_of!(stg_MSG_THROWTO_info).cast_mut(),
                            Ordering::Release,
                        );
                    }
                    _ => pbarf(
                        c"executeMessage: invalid throwTo result for message %p".as_ptr(),
                        message.cast(),
                    ),
                }
                return;
            }
            if info == ptr::addr_of!(stg_MSG_BLACKHOLE_info).cast_mut() {
                if messageBlackHole(cap, message.cast()) == 0 {
                    tryWakeupThread(cap, read_ptr(message, MSG_BLACKHOLE_TSO).cast());
                }
                return;
            }
            if info == ptr::addr_of!(stg_IND_info).cast_mut()
                || info == ptr::addr_of!(stg_MSG_NULL_info).cast_mut()
            {
                return;
            }
            if info == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut() {
                core::hint::spin_loop();
                continue;
            }
            if info == ptr::addr_of!(stg_MSG_CLONE_STACK_info).cast_mut() {
                handleCloneStackMessage(cap, message.cast());
                return;
            }
            if info == ptr::addr_of!(stg_MSG_UPD_TSO_FLAG_info).cast_mut() {
                let tso = load_ptr(message, MSG_UPD_TSO, Ordering::Relaxed);
                let flag = message.add(MSG_UPD_FLAG).cast::<usize>().read() as u32;
                let set = message.add(MSG_UPD_SET).cast::<usize>().read() as c_int;
                updThreadFlag(cap, tso.cast(), flag, set);
                return;
            }
            pbarf(c"executeMessage: %p".as_ptr(), info.cast());
        }
    }
}

// These messages contain data. Entering one is an RTS error.
core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .quad 4
    .long 50
    .long 0
    .globl stg_MSG_THROWTO_info
    .type stg_MSG_THROWTO_info, @function
stg_MSG_THROWTO_info:
    subq $8, %rsp
    leaq .Lentered_throwto(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_THROWTO_info, .-stg_MSG_THROWTO_info

    .balign 8
    .quad 3
    .long 50
    .long 0
    .globl stg_MSG_CLONE_STACK_info
    .type stg_MSG_CLONE_STACK_info, @function
stg_MSG_CLONE_STACK_info:
    subq $8, %rsp
    leaq .Lentered_clone_stack(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_CLONE_STACK_info, .-stg_MSG_CLONE_STACK_info

    .balign 8
    .long 2
    .long 2
    .long 50
    .long 0
    .globl stg_MSG_UPD_TSO_FLAG_info
    .type stg_MSG_UPD_TSO_FLAG_info, @function
stg_MSG_UPD_TSO_FLAG_info:
    subq $8, %rsp
    leaq .Lentered_upd_tso_flag(%rip), %rdi
    movq %rbx, %rsi
    call pbarf@PLT
    ud2
    .size stg_MSG_UPD_TSO_FLAG_info, .-stg_MSG_UPD_TSO_FLAG_info

    .section .rodata
.Lentered_throwto:
    .asciz "MSG_THROWTO object (%p) entered!"
.Lentered_clone_stack:
    .asciz "stg_MSG_CLONE_STACK object (%p) entered!"
.Lentered_upd_tso_flag:
    .asciz "stg_MSG_UPD_TSO_FLAG object (%p) entered!"
"#,
    options(att_syntax)
);
