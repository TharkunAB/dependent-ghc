#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicU16, AtomicU32, AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static nonmoving_write_barrier_enabled: usize;
    fn __errno_location() -> *mut c_int;
    fn threadPaused(cap: *mut u8, tso: *mut u8);
    fn waitForCapability(out: *mut *mut u8, task: *mut u8);
    fn updateRemembSetPushClosure(cap: *mut u8, closure: *mut u8);
    fn maybePerformBlockedException(cap: *mut c_void, tso: *mut u8) -> c_int;
    fn dirty_TSO(cap: *mut c_void, tso: *mut u8);
    fn dirty_STACK(cap: *mut c_void, stack: *mut u8);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn end_queue() -> *mut u8 {
    (&raw const stg_END_TSO_QUEUE_closure).cast_mut()
}

// Note [Vanilla suspended calls]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep each suspended InCall on the capability list. The garbage collector
// uses this list to find its TSO. The same OS thread owns the InCall before
// and after the foreign call.

unsafe fn suspend_task(cap: *mut u8, incall: *mut u8) {
    unsafe {
        if !read::<*mut u8>(incall, INCALL_NEXT).is_null()
            || !read::<*mut u8>(incall, INCALL_PREV).is_null()
        {
            barf(c"suspendThread: InCall already linked".as_ptr());
        }
        let head = read::<*mut u8>(cap, CAP_SUSPENDED_CCALLS);
        write(incall, INCALL_NEXT, head);
        write(incall, INCALL_PREV, ptr::null_mut::<u8>());
        if !head.is_null() {
            write(head, INCALL_PREV, incall);
        }
        write(cap, CAP_SUSPENDED_CCALLS, incall);
        let count = read::<u32>(cap, CAP_N_SUSPENDED_CCALLS);
        write(cap, CAP_N_SUSPENDED_CCALLS, count.wrapping_add(1));
    }
}

unsafe fn recover_suspended_task(cap: *mut u8, incall: *mut u8) {
    unsafe {
        let previous = read::<*mut u8>(incall, INCALL_PREV);
        let next = read::<*mut u8>(incall, INCALL_NEXT);
        if previous.is_null() {
            if read::<*mut u8>(cap, CAP_SUSPENDED_CCALLS) != incall {
                barf(c"resumeThread: InCall is not the suspended-list head".as_ptr());
            }
            write(cap, CAP_SUSPENDED_CCALLS, next);
        } else {
            write(previous, INCALL_NEXT, next);
        }
        if !next.is_null() {
            write(next, INCALL_PREV, previous);
        }
        write(incall, INCALL_NEXT, ptr::null_mut::<u8>());
        write(incall, INCALL_PREV, ptr::null_mut::<u8>());
        let count = read::<u32>(cap, CAP_N_SUSPENDED_CCALLS);
        if count == 0 {
            barf(c"resumeThread: suspended-list count underflow".as_ptr());
        }
        write(cap, CAP_N_SUSPENDED_CCALLS, count - 1);
    }
}

/// Suspend a TSO before a safe foreign call.
///
/// # Safety
///
/// `reg` must be the current capability register table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn suspendThread(reg: *mut u8, interruptible: bool) -> *mut u8 {
    unsafe {
        let saved_errno = __errno_location().read();
        let cap = reg.sub(CAP_REG_OFFSET);
        let task = read::<*mut u8>(cap, CAP_RUNNING_TASK);
        let tso = read::<*mut u8>(cap, CAP_CURRENT_TSO);
        if task.is_null() || tso.is_null() {
            barf(c"suspendThread: no running Task or TSO".as_ptr());
        }
        AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
            .store(THREAD_RUN_GHC_VALUE as u16, Ordering::Relaxed);
        threadPaused(cap, tso);
        write(tso, TSO_BLOCK_UNUSED, end_queue());
        let why = if interruptible {
            BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE
        } else {
            BLOCKED_ON_CCALL_VALUE
        };
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).store(why as u32, Ordering::Release);

        let incall = read::<*mut u8>(task, TASK_INCALL);
        if incall.is_null() {
            barf(c"suspendThread: Task has no InCall".as_ptr());
        }
        write(incall, INCALL_SUSPENDED_TSO, tso);
        write(incall, INCALL_SUSPENDED_CAP, cap);
        write(cap, CAP_CURRENT_TSO, ptr::null_mut::<u8>());
        suspend_task(cap, incall);
        write(cap, CAP_IN_HASKELL, false);
        __errno_location().write(saved_errno);
        task
    }
}

/// Resume a TSO after a safe foreign call.
///
/// # Safety
///
/// `task` must be the token returned by `suspendThread` on this OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resumeThread(task: *mut u8) -> *mut u8 {
    unsafe {
        let saved_errno = __errno_location().read();
        let incall = read::<*mut u8>(task, TASK_INCALL);
        if incall.is_null() {
            barf(c"resumeThread: Task has no InCall".as_ptr());
        }
        let mut cap = read::<*mut u8>(incall, INCALL_SUSPENDED_CAP);
        if cap.is_null() {
            barf(c"resumeThread: InCall has no suspended capability".as_ptr());
        }
        write(task, TASK_CAP, cap);
        waitForCapability(&raw mut cap, task);
        recover_suspended_task(cap, incall);

        let tso = read::<*mut u8>(incall, INCALL_SUSPENDED_TSO);
        write(incall, INCALL_SUSPENDED_TSO, ptr::null_mut::<u8>());
        write(incall, INCALL_SUSPENDED_CAP, ptr::null_mut::<u8>());
        if tso.is_null() {
            barf(c"resumeThread: InCall has no suspended TSO".as_ptr());
        }
        let why = AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire);
        if why as usize != BLOCKED_ON_CCALL_VALUE
            && why as usize != BLOCKED_ON_CCALL_INTERRUPTIBLE_VALUE
        {
            barf(c"resumeThread: TSO is not blocked on a foreign call".as_ptr());
        }
        let old_link = read::<*mut u8>(tso, TSO_LINK);
        if AtomicUsize::from_ptr((&raw const nonmoving_write_barrier_enabled).cast_mut())
            .load(Ordering::Relaxed)
            != 0
        {
            updateRemembSetPushClosure(cap, old_link);
        }
        write(tso, TSO_LINK, end_queue());
        if read::<*mut u8>(tso, TSO_BLOCK_UNUSED) != end_queue() {
            barf(c"resumeThread: TSO block field is not the queue end".as_ptr());
        }
        AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
            .store(NOT_BLOCKED_VALUE as u32, Ordering::Release);
        if read::<u32>(tso, TSO_FLAGS) as usize & TSO_BLOCKEX_VALUE == 0
            && read::<*mut u8>(tso, TSO_BLOCKED_EXCEPTIONS) != end_queue()
        {
            maybePerformBlockedException(cap.cast(), tso);
        }
        write(cap, CAP_CURRENT_TSO, tso);
        write(cap, CAP_IN_HASKELL, true);
        __errno_location().write(saved_errno);
        dirty_TSO(cap.cast(), tso);
        dirty_STACK(cap.cast(), read::<*mut u8>(tso, TSO_STACKOBJ));
        cap.add(CAP_REG_OFFSET)
    }
}
