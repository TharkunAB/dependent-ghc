#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::hint::spin_loop;
use core::sync::atomic::{AtomicPtr, AtomicU8, AtomicU32, AtomicUsize, Ordering};

include!(env!("MVAR_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static n_capabilities: u32;
    static mut nonmoving_write_barrier_enabled: usize;
    static stg_WHITEHOLE_info: u8;
    static stg_MVAR_CLEAN_info: u8;
    static stg_MVAR_DIRTY_info: u8;
    static stg_MVAR_TSO_QUEUE_info: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_NO_FINALIZER_closure: u8;
    static stg_IND_info: u8;
    static stg_MSG_NULL_info: u8;
    static stg_ret_p_info: u8;
    fn yieldThread();
    fn dirty_MVAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void);
    fn update_MVAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void);
    fn recordClosureMutated(cap: *mut c_void, closure: *mut u8);
    fn dirty_STACK(cap: *mut c_void, stack: *mut u8);
    fn updateRemembSetPushClosure_(reg: *mut c_void, closure: *mut u8);
    fn tryWakeupThread(cap: *mut c_void, tso: *mut u8);
}

type Ptr = *mut u8;

#[repr(C)]
struct Outcome {
    value: Ptr,
    hp: Ptr,
}

const DONE: usize = 0;
const BLOCK: usize = 1;
const GC: usize = 2;
const EMPTY: usize = 3;

#[inline]
fn end_queue() -> Ptr {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
unsafe fn write_ptr(base: Ptr, offset: usize, value: Ptr) {
    unsafe { base.add(offset).cast::<Ptr>().write(value) }
}

#[inline]
unsafe fn atomic_ptr(base: Ptr, offset: usize) -> &'static AtomicPtr<u8> {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast()) }
}

#[inline]
unsafe fn load_ptr(base: Ptr, offset: usize, order: Ordering) -> Ptr {
    unsafe { atomic_ptr(base, offset).load(order) }
}

#[inline]
unsafe fn store_ptr(base: Ptr, offset: usize, value: Ptr, order: Ordering) {
    unsafe { atomic_ptr(base, offset).store(value, order) }
}

#[inline]
unsafe fn barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe { AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled) }
            .load(Ordering::Relaxed)
            != 0
}

#[inline]
unsafe fn lock_mvar(mvar: Ptr) -> Ptr {
    let slot = unsafe { atomic_ptr(mvar, MVAR_INFO) };
    if !cfg!(ghc_rts_threaded)
        || unsafe {
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed)
        } == 1
    {
        return slot.load(Ordering::Relaxed);
    }
    let whitehole = (&raw const stg_WHITEHOLE_info).cast_mut();
    loop {
        for _ in 0..SPIN_COUNT_VALUE {
            let previous = slot.swap(whitehole, Ordering::SeqCst);
            if previous != whitehole {
                return previous;
            }
            spin_loop();
        }
        unsafe { yieldThread() };
    }
}

#[inline]
unsafe fn unlock_mvar(mvar: Ptr, info: Ptr) {
    unsafe { store_ptr(mvar, MVAR_INFO, info, Ordering::Release) };
}

#[inline]
unsafe fn live_queue(mut queue: Ptr) -> Ptr {
    unsafe {
        while queue != end_queue() {
            let info = load_ptr(queue, QUEUE_INFO, Ordering::Acquire);
            if info != (&raw const stg_IND_info).cast_mut()
                && info != (&raw const stg_MSG_NULL_info).cast_mut()
            {
                break;
            }
            queue = load_ptr(queue, INDIRECTEE, Ordering::Acquire);
        }
    }
    queue
}

#[inline]
unsafe fn finish_put(stack: Ptr, base: Ptr) -> Ptr {
    let old_sp = unsafe { read_ptr(stack, STACK_SP) };
    if unsafe { barrier_enabled() } {
        unsafe {
            updateRemembSetPushClosure_(base.cast(), read_ptr(old_sp, 16));
            updateRemembSetPushClosure_(base.cast(), read_ptr(old_sp, 8));
        }
    }
    unsafe { write_ptr(stack, STACK_SP, old_sp.wrapping_add(24)) };
    unsafe { read_ptr(old_sp, 16) }
}

#[inline]
unsafe fn finish_take(stack: Ptr, value: Ptr) {
    let sp = unsafe { read_ptr(stack, STACK_SP) };
    unsafe {
        store_ptr(sp, 8, value, Ordering::Relaxed);
        store_ptr(
            sp,
            0,
            (&raw const stg_ret_p_info).cast_mut(),
            Ordering::Relaxed,
        );
    }
}

#[inline]
unsafe fn unlink_waiter(tso: Ptr) {
    unsafe { store_ptr(tso, TSO_LINK, end_queue(), Ordering::Release) };
}

#[inline]
unsafe fn queue_waiter(base: Ptr, mvar: Ptr, hp: Ptr, out: *mut Outcome, kind: usize) -> usize {
    let next_hp = hp.wrapping_add(QUEUE_BYTES);
    unsafe { (*out).hp = next_hp };
    let limit = unsafe { read_ptr(base, REG_HP_LIM) };
    if next_hp.addr() > limit.addr() {
        unsafe { unlock_mvar(mvar, (&raw const stg_MVAR_DIRTY_info).cast_mut()) };
        return GC;
    }
    let queue = hp.wrapping_add(8);
    let tso = unsafe { read_ptr(base, REG_CURRENT_TSO) };
    let old_head = unsafe { load_ptr(mvar, MVAR_HEAD, Ordering::Relaxed) };
    unsafe {
        write_ptr(
            queue,
            QUEUE_LINK,
            if kind == BLOCKED_ON_MVAR_READ_VALUE {
                old_head
            } else {
                end_queue()
            },
        );
        write_ptr(queue, QUEUE_TSO, tso);
        write_ptr(
            queue,
            QUEUE_INFO,
            (&raw const stg_MVAR_TSO_QUEUE_info).cast_mut(),
        );
        if kind == BLOCKED_ON_MVAR_READ_VALUE {
            store_ptr(mvar, MVAR_HEAD, queue, Ordering::Release);
            if load_ptr(mvar, MVAR_TAIL, Ordering::Relaxed) == end_queue() {
                write_ptr(mvar, MVAR_TAIL, queue);
            }
        } else {
            if old_head == end_queue() {
                store_ptr(mvar, MVAR_HEAD, queue, Ordering::Release);
            } else {
                let tail = load_ptr(mvar, MVAR_TAIL, Ordering::Relaxed);
                store_ptr(tail, QUEUE_LINK, queue, Ordering::Release);
                recordClosureMutated(base.wrapping_sub(CAP_REG_OFFSET).cast(), tail);
            }
            write_ptr(mvar, MVAR_TAIL, queue);
        }
        write_ptr(tso, TSO_LINK, queue);
        write_ptr(tso, TSO_BLOCK_MVAR, mvar);
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).store(kind as u32, Ordering::Release);
    }
    BLOCK
}

// Note [Native MVar wakeups]
// ~~~~~~~~~~~~~~~~~~~~~~~~~
// The MVar lock covers queue changes and stack changes for a blocked thread.
// A blocked take gets its result before wakeup. A blocked put leaves its value
// in the MVar before wakeup. The block entries release the MVar lock after
// they save the blocked thread's stack frame.

#[inline]
unsafe fn take_mvar(base: Ptr, mvar: Ptr, hp: Ptr, out: *mut Outcome, blocking: bool) -> usize {
    unsafe {
        (*out).hp = hp;
        let info = lock_mvar(mvar);
        let value = load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed);
        if value == end_queue() {
            if !blocking {
                unlock_mvar(mvar, info);
                (*out).value = (&raw const stg_NO_FINALIZER_closure).cast_mut();
                return EMPTY;
            }
            if info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
                dirty_MVAR(base.cast(), mvar, value.cast());
            }
            return queue_waiter(base, mvar, hp, out, BLOCKED_ON_MVAR_VALUE);
        }
        (*out).value = value;
        let queue = live_queue(load_ptr(mvar, MVAR_HEAD, Ordering::Relaxed));
        if queue == end_queue() {
            write_ptr(mvar, MVAR_VALUE, end_queue());
            unlock_mvar(mvar, info);
            if blocking && barrier_enabled() {
                updateRemembSetPushClosure_(base.cast(), value);
            }
            return DONE;
        }
        if info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
            dirty_MVAR(base.cast(), mvar, value.cast());
        }
        let tso = read_ptr(queue, QUEUE_TSO);
        let next = read_ptr(queue, QUEUE_LINK);
        write_ptr(mvar, MVAR_HEAD, next);
        if next == end_queue() {
            write_ptr(mvar, MVAR_TAIL, end_queue());
        }
        let stack = read_ptr(tso, TSO_STACKOBJ);
        write_ptr(mvar, MVAR_VALUE, finish_put(stack, base));
        unlink_waiter(tso);
        tryWakeupThread(base.wrapping_sub(CAP_REG_OFFSET).cast(), tso);
        unlock_mvar(mvar, (&raw const stg_MVAR_DIRTY_info).cast_mut());
        DONE
    }
}

#[inline]
unsafe fn fill_empty(base: Ptr, mvar: Ptr, value: Ptr, mut info: Ptr, external: bool) {
    unsafe {
        if !external && info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
            update_MVAR(
                base.cast(),
                mvar,
                load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed).cast(),
            );
        }
        let cap = base.wrapping_sub(CAP_REG_OFFSET);
        loop {
            let queue = live_queue(load_ptr(mvar, MVAR_HEAD, Ordering::Relaxed));
            if queue == end_queue() {
                if external && info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
                    dirty_MVAR(
                        base.cast(),
                        mvar,
                        load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed).cast(),
                    );
                }
                write_ptr(mvar, MVAR_VALUE, value);
                if !external && info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
                    dirty_MVAR(base.cast(), mvar, value.cast());
                }
                unlock_mvar(mvar, (&raw const stg_MVAR_DIRTY_info).cast_mut());
                return;
            }
            let tso = read_ptr(queue, QUEUE_TSO);
            let next = read_ptr(queue, QUEUE_LINK);
            write_ptr(mvar, MVAR_HEAD, next);
            if next == end_queue() {
                write_ptr(mvar, MVAR_TAIL, end_queue());
            } else if info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
                dirty_MVAR(
                    base.cast(),
                    mvar,
                    load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed).cast(),
                );
                info = (&raw const stg_MVAR_DIRTY_info).cast_mut();
            }
            let why = AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire);
            let stack = read_ptr(tso, TSO_STACKOBJ);
            let clean =
                AtomicU8::from_ptr(stack.add(STACK_DIRTY).cast()).load(Ordering::Relaxed) & 1 == 0;
            if clean && !external {
                dirty_STACK(cap.cast(), stack);
            }
            finish_take(stack, value);
            unlink_waiter(tso);
            if clean && external {
                dirty_STACK(cap.cast(), stack);
            }
            tryWakeupThread(cap.cast(), tso);
            if why != BLOCKED_ON_MVAR_READ_VALUE as u32 {
                unlock_mvar(mvar, info);
                return;
            }
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn performTryPutMVar(cap: Ptr, mvar: Ptr, value: Ptr) -> bool {
    let info = unsafe { lock_mvar(mvar) };
    if unsafe { load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed) } != end_queue() {
        unsafe { unlock_mvar(mvar, info) };
        return false;
    }
    unsafe { fill_empty(cap.wrapping_add(CAP_REG_OFFSET), mvar, value, info, true) };
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_take(base: Ptr, mvar: Ptr, hp: Ptr, out: *mut Outcome) -> usize {
    unsafe { take_mvar(base, mvar, hp, out, true) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_try_take(base: Ptr, mvar: Ptr, out: *mut Outcome) -> usize {
    let hp = core::ptr::null_mut();
    let result = unsafe { take_mvar(base, mvar, hp, out, false) };
    if result == EMPTY {
        0
    } else {
        debug_assert_eq!(result, DONE);
        1
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_read(base: Ptr, mvar: Ptr, hp: Ptr, out: *mut Outcome) -> usize {
    unsafe {
        (*out).hp = hp;
        let info = lock_mvar(mvar);
        let value = load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed);
        if value != end_queue() {
            (*out).value = value;
            unlock_mvar(mvar, info);
            return DONE;
        }
        if info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
            dirty_MVAR(base.cast(), mvar, value.cast());
        }
        queue_waiter(base, mvar, hp, out, BLOCKED_ON_MVAR_READ_VALUE)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_try_read(_base: Ptr, mvar: Ptr, out: *mut Outcome) -> usize {
    unsafe {
        let info = lock_mvar(mvar);
        let value = load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed);
        (*out).value = if value == end_queue() {
            (&raw const stg_NO_FINALIZER_closure).cast_mut()
        } else {
            value
        };
        unlock_mvar(mvar, info);
        (value != end_queue()) as usize
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_put(
    base: Ptr,
    mvar: Ptr,
    value: Ptr,
    hp: Ptr,
    out: *mut Outcome,
) -> usize {
    unsafe {
        (*out).hp = hp;
        let info = lock_mvar(mvar);
        let old = load_ptr(mvar, MVAR_VALUE, Ordering::Relaxed);
        if old != end_queue() {
            if info == (&raw const stg_MVAR_CLEAN_info).cast_mut() {
                dirty_MVAR(base.cast(), mvar, old.cast());
            }
            return queue_waiter(base, mvar, hp, out, BLOCKED_ON_MVAR_VALUE);
        }
        fill_empty(base, mvar, value, info, false);
        DONE
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_mvar_take",
    ".hidden ghc_rust_mvar_try_take",
    ".hidden ghc_rust_mvar_read",
    ".hidden ghc_rust_mvar_try_read",
    ".hidden ghc_rust_mvar_put",
);

#[cfg(not(ghc_rts_profiling))]
core::arch::global_asm!(
    r#"
    .text
    .macro mvar_single name, helper, blocker
    .globl \name
    .type \name, @function
\name:
    subq $24, %rsp
    movq %r13, %rdi
    movq %rbx, %rsi
    movq %r12, %rdx
    movq %rsp, %rcx
    call \helper@PLT
    movq 8(%rsp), %r12
    movq (%rsp), %r11
    addq $24, %rsp
    cmpq $2, %rax
    je .L\name\()_gc
    cmpq $1, %rax
    je .L\name\()_block
    movq %r11, %rbx
    jmp *(%rbp)
.L\name\()_block:
    jmp \blocker@PLT
.L\name\()_gc:
    movq ${queue_bytes}, {hp_alloc}(%r13)
    subq $24, %rbp
    leaq .L\name\()_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    leaq \name(%rip), %rax
    movq %rax, 16(%rbp)
    jmp stg_gc_noregs@PLT
    .balign 8
    .quad 0x82
    .long {ret_small_type}
    .long 0
.L\name\()_gc_info:
    movq 16(%rbp), %r11
    movq 8(%rbp), %rbx
    addq $24, %rbp
    jmp *%r11
    .size \name, .-\name
    .endm

    mvar_single stg_takeMVarzh, ghc_rust_mvar_take, stg_block_takemvar
    mvar_single stg_readMVarzh, ghc_rust_mvar_read, stg_block_readmvar

    .globl stg_putMVarzh
    .type stg_putMVarzh, @function
stg_putMVarzh:
    subq $24, %rsp
    movq %r13, %rdi
    movq %rbx, %rsi
    movq %r14, %rdx
    movq %r12, %rcx
    movq %rsp, %r8
    call ghc_rust_mvar_put@PLT
    movq 8(%rsp), %r12
    addq $24, %rsp
    cmpq $2, %rax
    je .Lput_mvar_gc
    cmpq $1, %rax
    je .Lput_mvar_block
    jmp *(%rbp)
.Lput_mvar_block:
    jmp stg_block_putmvar@PLT
.Lput_mvar_gc:
    movq ${queue_bytes}, {hp_alloc}(%r13)
    subq $32, %rbp
    leaq .Lput_mvar_gc_info(%rip), %rax
    movq %rax, (%rbp)
    movq %rbx, 8(%rbp)
    movq %r14, 16(%rbp)
    leaq stg_putMVarzh(%rip), %rax
    movq %rax, 24(%rbp)
    jmp stg_gc_noregs@PLT
    .size stg_putMVarzh, .-stg_putMVarzh

    .balign 8
    .quad 0x103
    .long {ret_small_type}
    .long 0
.Lput_mvar_gc_info:
    movq 24(%rbp), %r11
    movq 16(%rbp), %r14
    movq 8(%rbp), %rbx
    addq $32, %rbp
    jmp *%r11

    .macro mvar_try name, helper
    .globl \name
    .type \name, @function
\name:
    subq $24, %rsp
    movq %r13, %rdi
    movq %rbx, %rsi
    movq %rsp, %rdx
    call \helper@PLT
    movq (%rsp), %r14
    addq $24, %rsp
    movq %rax, %rbx
    jmp *(%rbp)
    .size \name, .-\name
    .endm

    mvar_try stg_tryTakeMVarzh, ghc_rust_mvar_try_take
    mvar_try stg_tryReadMVarzh, ghc_rust_mvar_try_read
"#,
    queue_bytes = const QUEUE_BYTES,
    hp_alloc = const REG_HP_ALLOC,
    ret_small_type = const RET_SMALL_TYPE,
    options(att_syntax)
);
