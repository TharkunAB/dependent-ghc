#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

include!(env!("SCHEDULE_QUEUE_LAYOUT_RS"));

#[repr(C)]
struct RunQueueLayout {
    head_offset: usize,
    tail_offset: usize,
    count_offset: usize,
    prev_offset: usize,
    link_offset: usize,
    end: *mut c_void,
}

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    #[cfg(ghc_rts_threaded)]
    static enabled_capabilities: u32;
    #[cfg(ghc_rts_threaded)]
    static mut capabilities: *mut *mut u8;
    #[cfg(ghc_rts_threaded)]
    fn tryWakeupThread(cap: *mut c_void, tso: *mut c_void);
    #[cfg(ghc_rts_threaded)]
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_append_run_queue(cap: *mut u8, tso: *mut u8, layout: *const RunQueueLayout);
    fn ghc_rust_push_run_queue(cap: *mut u8, tso: *mut u8, layout: *const RunQueueLayout);
    fn ghc_rust_remove_run_queue(cap: *mut u8, tso: *mut u8, layout: *const RunQueueLayout);
}

#[inline]
fn queue_layout() -> RunQueueLayout {
    RunQueueLayout {
        head_offset: CAP_RUN_QUEUE_HD,
        tail_offset: CAP_RUN_QUEUE_TL,
        count_offset: CAP_N_RUN_QUEUE,
        prev_offset: TSO_PREV,
        link_offset: TSO_LINK,
        end: (&raw const stg_END_TSO_QUEUE_closure).cast_mut().cast(),
    }
}

// Note [Native run queue ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The task that owns a capability changes its run queue. The queue sentinel
// is a static closure. The selected RTS way sets the field offsets.

/// Add a runnable TSO at the end of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap`. `tso` must be runnable with a sentinel link.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void) {
    unsafe { ghc_rust_append_run_queue(cap.cast(), tso.cast(), &queue_layout()) };
}

/// Add a runnable TSO at the front of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap`. `tso` must be runnable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pushOnRunQueue(cap: *mut c_void, tso: *mut c_void) {
    unsafe { ghc_rust_push_run_queue(cap.cast(), tso.cast(), &queue_layout()) };
}

/// Move a queued TSO to the front of its capability's run queue.
///
/// # Safety
///
/// The caller must own `cap`. `tso` must already be in its run queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn promoteInRunQueue(cap: *mut c_void, tso: *mut c_void) {
    let layout = queue_layout();
    unsafe {
        ghc_rust_remove_run_queue(cap.cast(), tso.cast(), &layout);
        ghc_rust_push_run_queue(cap.cast(), tso.cast(), &layout);
    }
}

/// Schedule a TSO after the threads already in the run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass a runnable `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleThread(cap: *mut c_void, tso: *mut c_void) {
    unsafe { appendToRunQueue(cap, tso) };
}

/// Schedule a TSO before the threads already in the run queue.
///
/// # Safety
///
/// The caller must own `cap` and pass a runnable `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleThreadNow(cap: *mut c_void, tso: *mut c_void) {
    unsafe { pushOnRunQueue(cap, tso) };
}

/// Move a thread to another capability through its wakeup path.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn migrateThread(from: *mut c_void, tso: *mut c_void, to: *mut c_void) {
    unsafe {
        let tso = tso.cast::<u8>();
        tso.add(TSO_BLOCK_UNUSED)
            .cast::<*mut u8>()
            .write((&raw const stg_END_TSO_QUEUE_closure).cast_mut());
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
            .store(THREAD_MIGRATING_VALUE as u32, Ordering::Release);
        tso.add(TSO_CAP).cast::<*mut c_void>().write(to);
        tryWakeupThread(from, tso.cast());
    }
}

/// Schedule a thread on a requested capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleThreadOn(cap: *mut c_void, cpu: usize, tso: *mut c_void) {
    unsafe {
        let tso_bytes = tso.cast::<u8>();
        AtomicU32::from_ptr(tso_bytes.add(TSO_FLAGS).cast())
            .fetch_or(TSO_LOCKED_VALUE as u32, Ordering::Relaxed);
        #[cfg(ghc_rts_threaded)]
        {
            let enabled = AtomicU32::from_ptr((&raw const enabled_capabilities).cast_mut())
                .load(Ordering::Relaxed) as usize;
            if enabled == 0 {
                barf(c"scheduleThreadOn: no enabled capability".as_ptr());
            }
            let destination = capabilities.add(cpu % enabled).read();
            if destination == cap.cast() {
                appendToRunQueue(cap, tso);
            } else {
                migrateThread(cap, tso, destination.cast());
            }
            AtomicI32::from_ptr(destination.add(CAP_CONTEXT_SWITCH).cast())
                .store(1, Ordering::Relaxed);
        }
        #[cfg(not(ghc_rts_threaded))]
        {
            let _ = cpu;
            appendToRunQueue(cap, tso);
            AtomicI32::from_ptr(cap.cast::<u8>().add(CAP_CONTEXT_SWITCH).cast())
                .store(1, Ordering::Relaxed);
        }
    }
}

core::arch::global_asm!(
    r#"
    .text
    .balign 8
    .long 0
    .long 1
    .long 7
    .long 0
    .globl stg_END_TSO_QUEUE_info
    .type stg_END_TSO_QUEUE_info, @function
stg_END_TSO_QUEUE_info:
    subq $8, %rsp
    leaq .Lqueue_entered(%rip), %rdi
    movq %rbx, %rsi
    xorl %eax, %eax
    call pbarf@PLT
    ud2
    .size stg_END_TSO_QUEUE_info, .-stg_END_TSO_QUEUE_info

    .section .data
    .balign 8
    .globl stg_END_TSO_QUEUE_closure
    .type stg_END_TSO_QUEUE_closure, @object
stg_END_TSO_QUEUE_closure:
    .quad stg_END_TSO_QUEUE_info
    .size stg_END_TSO_QUEUE_closure, 8

    .section .rodata
.Lqueue_entered:
    .asciz "END_TSO_QUEUE object (%p) entered!"
"#,
    options(att_syntax)
);
