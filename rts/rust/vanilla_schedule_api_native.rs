#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut allocated_bytes_at_heapoverflow: u64 = 0;
#[unsafe(no_mangle)]
pub static mut heap_overflow: bool = false;
#[unsafe(no_mangle)]
pub static mut allocLimitKill: bool = true;
#[unsafe(no_mangle)]
pub static mut allocLimitRunHook: bool = false;

unsafe extern "C" {
    static sched_state: AtomicUsize;
    static RtsFlags: u8;
    fn initCapabilities();
    fn initTaskManager();
    fn freeTaskManager() -> u32;
    fn freeCapabilities();
    fn createIOThread(cap: *mut c_void, stack_words: usize, action: *mut c_void) -> *mut u8;
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn ghc_rust_schedule(cap: *mut u8, task: *mut u8) -> *mut u8;
    fn deRefStablePtr(stable: *mut c_void) -> *mut c_void;
    fn getStablePtr(closure: *mut c_void) -> *mut c_void;
    fn ghc_rust_rts_eval_stable_io(
        cap: *mut *mut c_void,
        closure: *mut c_void,
        result: *mut *mut c_void,
        stack_size: usize,
        run_main: *mut c_void,
        flags_offset: usize,
        flags_mask: u32,
    );
    fn rts_getSchedStatus(cap: *mut u8) -> i32;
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

/// Initialize the single-capability scheduler.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initScheduler() {
    unsafe {
        sched_state.store(0, Ordering::SeqCst);
        allocated_bytes_at_heapoverflow = 0;
        initCapabilities();
        initTaskManager();
    }
}

/// Free scheduler state after all Tasks stop.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeScheduler() {
    unsafe {
        if freeTaskManager() == 0 {
            freeCapabilities();
        }
    }
}

/// Configure allocation-limit handling for scheduler Tasks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setAllocLimitKill(should_kill: bool, should_hook: bool) {
    unsafe {
        allocLimitKill = should_kill;
        allocLimitRunHook = should_hook;
    }
}

/// Run a bound TSO until it returns to its caller.
///
/// # Safety
///
/// `tso` and `cap_slot` must be live. The current Task must own `cap_slot`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleWaitThread(
    tso: *mut u8,
    result: *mut *mut c_void,
    cap_slot: *mut *mut u8,
) {
    unsafe {
        let cap = cap_slot.read();
        let task = read::<*mut u8>(cap, CAP_RUNNING_TASK);
        let incall = read::<*mut u8>(task, TASK_INCALL);
        write(tso, TSO_BOUND, incall);
        write(tso, TSO_CAP, cap);
        write(incall, INCALL_TSO, tso);
        write(incall, INCALL_RET, result);
        write(incall, INCALL_RSTAT, NO_STATUS_VALUE as u32);
        appendToRunQueue(cap.cast(), tso.cast());
        cap_slot.write(ghc_rust_schedule(cap, task));
    }
}

/// Evaluate an I/O action without forcing its result.
///
/// # Safety
///
/// `cap_slot` must point to a capability owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalLazyIO(
    cap_slot: *mut *mut u8,
    action: *mut c_void,
    result: *mut *mut c_void,
) {
    unsafe {
        let stack_words = read::<u32>(&raw const RtsFlags, FLAGS_INITIAL_STACK) as usize;
        let tso = createIOThread(cap_slot.read().cast(), stack_words, action);
        scheduleWaitThread(tso, result, cap_slot);
    }
}

/// Evaluate an I/O action with an explicit initial stack size.
///
/// # Safety
///
/// The safety contract is the same as `rts_evalLazyIO`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalLazyIO_(
    cap_slot: *mut *mut u8,
    action: *mut c_void,
    stack_words: u32,
    result: *mut *mut c_void,
) {
    unsafe {
        let tso = createIOThread(cap_slot.read().cast(), stack_words as usize, action);
        scheduleWaitThread(tso, result, cap_slot);
    }
}

/// Evaluate an action held by a stable pointer.
///
/// # Safety
///
/// `cap_slot` must name a capability owned by the current Task. `stable`
/// must be valid. A non-null `result` must remain writable until return.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalStableIO(
    cap_slot: *mut *mut u8,
    stable: *mut c_void,
    result: *mut *mut c_void,
) {
    unsafe {
        let closure = deRefStablePtr(stable);
        let mut value = core::ptr::null_mut();
        ghc_rust_rts_eval_stable_io(
            cap_slot.cast(),
            closure,
            &raw mut value,
            read::<u32>(&raw const RtsFlags, FLAGS_INITIAL_STACK) as usize,
            core::ptr::null_mut(),
            TSO_FLAGS,
            (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32,
        );
        if rts_getSchedStatus(cap_slot.read()) == STATUS_SUCCESS_VALUE as i32 && !result.is_null() {
            if value.is_null() {
                barf(c"rts_evalStableIO: missing successful result".as_ptr());
            }
            result.write(getStablePtr(value));
        }
    }
}
