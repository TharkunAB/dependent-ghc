#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicUsize, Ordering};

include!(env!("SCHEDULER_WORKER_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut sched_state: usize = 0;

static RECENT_ACTIVITY: AtomicUsize = AtomicUsize::new(0);
static IDLE_TICKS_TO_GC: AtomicI32 = AtomicI32::new(0);
static INTER_GC_TICKS_TO_GC: AtomicI32 = AtomicI32::new(0);

const ACTIVITY_YES: usize = 0;
const ACTIVITY_MAYBE_NO: usize = 1;
const ACTIVITY_INACTIVE: usize = 2;
const ACTIVITY_PAUSED: usize = 3;
const ACTIVITY_DONE_GC: usize = 4;

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static program_invocation_short_name: *const c_char;
    fn createIOThread(cap: *mut c_void, stack_words: usize, action: *mut c_void) -> *mut u8;
    fn deRefStablePtr(stable: *mut c_void) -> *mut c_void;
    fn getStablePtr(closure: *mut c_void) -> *mut c_void;
    fn rts_getSchedStatus(cap: *mut c_void) -> c_int;
    fn ghc_rust_rts_eval_stable_io(
        cap_slot: *mut *mut c_void,
        closure: *mut c_void,
        result: *mut *mut c_void,
        stack_words: usize,
        run_main: *mut c_void,
        flags_offset: usize,
        flags_mask: u32,
    );
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn ghc_rust_schedule(cap: *mut c_void, task: *mut c_void) -> *mut u8;
    fn releaseCapability_(cap: *mut c_void, always_wakeup: bool);
    fn ghc_rust_new_worker_task() -> *mut u8;
    fn ghc_rust_bind_worker_task(task: *mut c_void);
    fn workerTaskStop(task: *mut c_void);
    fn setThreadAffinity(capability: u32, count: u32);
    fn wakeUpRts();
    fn pauseTimer();
    fn unpauseTimer();
    fn pthread_create(
        thread: *mut usize,
        attr: *const c_void,
        start: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        argument: *mut c_void,
    ) -> c_int;
    fn pthread_detach(thread: usize) -> c_int;
    fn pthread_self() -> usize;
    fn pthread_setname_np(thread: usize, name: *const c_char) -> c_int;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn sysErrorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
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
unsafe fn flags<T: Copy>(offset: usize) -> T {
    unsafe {
        ptr::addr_of!(RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<T>()
            .read()
    }
}

#[inline]
unsafe fn lock(base: *mut u8, offset: usize) {
    if unsafe { pthread_mutex_lock(base.add(offset).cast()) } != 0 {
        unsafe { barf(c"native scheduler: mutex lock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn unlock(base: *mut u8, offset: usize) {
    if unsafe { pthread_mutex_unlock(base.add(offset).cast()) } != 0 {
        unsafe { barf(c"native scheduler: mutex unlock failed".as_ptr()) };
    }
}

// Note [Bound evaluation ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The bound Task and TSO refer to each other before the TSO enters the run
// queue. The scheduler may move the Task to another capability. Return the
// capability selected by the scheduler to the caller.

/// Schedule one bound TSO and wait for its result.
///
/// # Safety
///
/// `tso` and `cap_slot` must be live. The current Task must own the input
/// capability and have an active InCall.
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
        let next = ghc_rust_schedule(cap.cast(), task.cast());
        cap_slot.write(next);
    }
}

/// Evaluate an I/O action without forcing its result.
///
/// # Safety
///
/// `cap_slot` must point to a capability owned by the current Task.
/// `result` must remain writable until the bound TSO finishes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalLazyIO(
    cap_slot: *mut *mut u8,
    action: *mut c_void,
    result: *mut *mut c_void,
) {
    unsafe {
        let stack_words = flags::<u32>(FLAGS_INITIAL_STACK) as usize;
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

/// Evaluate an action held by a stable pointer on the current bound Task.
///
/// # Safety
///
/// `cap_slot` must point to a capability owned by the current Task. `stable`
/// must be valid. A non-null `result` must remain writable until evaluation
/// completes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalStableIO(
    cap_slot: *mut *mut c_void,
    stable: *mut c_void,
    result: *mut *mut c_void,
) {
    unsafe {
        let closure = deRefStablePtr(stable);
        let mut value = ptr::null_mut();
        ghc_rust_rts_eval_stable_io(
            cap_slot,
            closure,
            &raw mut value,
            flags::<u32>(FLAGS_INITIAL_STACK) as usize,
            ptr::null_mut(),
            TSO_FLAGS,
            (TSO_BLOCKEX_VALUE | TSO_INTERRUPTIBLE_VALUE) as u32,
        );
        if rts_getSchedStatus(cap_slot.read()) == STATUS_SUCCESS as c_int && !result.is_null() {
            if value.is_null() {
                barf(c"rts_evalStableIO: missing successful result".as_ptr());
            }
            result.write(getStablePtr(value));
        }
    }
}

fn set_worker_name() {
    unsafe {
        let source = program_invocation_short_name.cast::<u8>();
        let mut name = [0u8; 16];
        let mut length = 0;
        while length < 13 && !source.is_null() && source.add(length).read() != 0 {
            name[length] = source.add(length).read();
            length += 1;
        }
        name[length] = b':';
        name[length + 1] = b'w';
        pthread_setname_np(pthread_self(), name.as_ptr().cast());
    }
}

unsafe extern "C" fn worker_start(argument: *mut c_void) -> *mut c_void {
    unsafe {
        let task = argument.cast::<u8>();
        lock(task, TASK_LOCK);
        let cap = read::<*mut u8>(task, TASK_CAP);
        unlock(task, TASK_LOCK);

        set_worker_name();
        if flags::<bool>(FLAGS_SET_AFFINITY) {
            setThreadAffinity(read(cap, CAP_NO), n_capabilities);
        }
        if flags::<bool>(FLAGS_NUMA) {
            barf(c"native worker: NUMA is not implemented".as_ptr());
        }
        ghc_rust_bind_worker_task(task.cast());
        scheduleWorker(cap, task);
        ptr::null_mut()
    }
}

// Note [Worker startup handoff]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The parent holds the Task lock while it assigns the capability and stores
// the new OS thread ID. The worker takes that lock before it binds the Task
// to thread-local storage. The capability lock remains held by the caller.

/// Start one worker Task for an owned capability.
///
/// # Safety
///
/// The caller must own `cap->lock`. The capability must not have a running
/// Task after the caller cleared it for handoff.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn startWorkerTask(cap: *mut u8) {
    unsafe {
        let task = ghc_rust_new_worker_task();
        lock(task, TASK_LOCK);
        write(task, TASK_CAP, cap);
        write(task, TASK_NODE, read::<u32>(cap, CAP_NODE));
        AtomicPtr::from_ptr(cap.add(CAP_RUNNING_TASK).cast()).store(task, Ordering::Relaxed);
        let mut thread = 0usize;
        if pthread_create(&raw mut thread, ptr::null(), worker_start, task.cast()) != 0 {
            sysErrorBelch(c"failed to create OS thread".as_ptr());
            stg_exit(1);
        }
        pthread_detach(thread);
        write(task, TASK_ID, thread);
        unlock(task, TASK_LOCK);
    }
}

/// Run a worker and release its Task after scheduling ends.
///
/// # Safety
///
/// `cap` and `task` must belong to this worker OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleWorker(cap: *mut u8, task: *mut u8) {
    unsafe {
        let next = ghc_rust_schedule(cap.cast(), task.cast());
        lock(next, CAP_LOCK);
        releaseCapability_(next.cast(), false);
        workerTaskStop(task.cast());
        unlock(next, CAP_LOCK);
    }
}

// Note [Native idle GC state]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The timer thread advances recent activity to inactive after the delay.
// The scheduler completes one idle GC and pauses the timer until activity
// resumes. A deadlock check may request that same GC directly.

#[inline]
fn recent_activity() -> usize {
    RECENT_ACTIVITY.load(Ordering::Relaxed)
}

#[inline]
fn set_recent_activity(value: usize) -> usize {
    RECENT_ACTIVITY.swap(value, Ordering::SeqCst)
}

#[inline]
fn ticks(duration: i64, interval: i64) -> i32 {
    match duration.checked_div(interval) {
        Some(value) => value as i32,
        None => unsafe { barf(c"idle GC tick interval is invalid".as_ptr()) },
    }
}

/// Return true when the scheduler owes an idle GC.
#[unsafe(no_mangle)]
pub extern "C" fn isIdleGcPending() -> bool {
    recent_activity() == ACTIVITY_INACTIVE
}

/// Advance the threaded idle-GC timer by one tick.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn handleIdleGcTick() {
    unsafe {
        let interval = flags::<i64>(FLAGS_TICK_INTERVAL);
        if interval == 0 {
            barf(c"idle GC tick with zero interval".as_ptr());
        }
        match recent_activity() {
            ACTIVITY_YES => {
                set_recent_activity(ACTIVITY_MAYBE_NO);
                let delay = flags::<i64>(FLAGS_IDLE_DELAY);
                IDLE_TICKS_TO_GC.store(ticks(delay, interval), Ordering::Relaxed);
            }
            ACTIVITY_MAYBE_NO => {
                let idle = IDLE_TICKS_TO_GC.load(Ordering::Relaxed);
                let between = INTER_GC_TICKS_TO_GC.load(Ordering::Relaxed);
                if idle == 0 && between == 0 {
                    if flags::<bool>(FLAGS_DO_IDLE_GC) {
                        set_recent_activity(ACTIVITY_INACTIVE);
                        let wait = flags::<i64>(FLAGS_INTER_IDLE_WAIT);
                        INTER_GC_TICKS_TO_GC.store(ticks(wait, interval), Ordering::Relaxed);
                        wakeUpRts();
                    } else {
                        set_recent_activity(ACTIVITY_PAUSED);
                        pauseTimer();
                    }
                } else {
                    if idle != 0 {
                        IDLE_TICKS_TO_GC.store(idle - 1, Ordering::Relaxed);
                    }
                    if between != 0 {
                        INTER_GC_TICKS_TO_GC.store(between - 1, Ordering::Relaxed);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Request one deadlock-detection GC unless one already completed.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcDeadlock() -> bool {
    if recent_activity() < ACTIVITY_DONE_GC {
        set_recent_activity(ACTIVITY_INACTIVE);
        true
    } else {
        false
    }
}

/// Record activity and resume the idle-GC timer when needed.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcActive() {
    match recent_activity() {
        ACTIVITY_PAUSED | ACTIVITY_DONE_GC => {
            let previous = set_recent_activity(ACTIVITY_YES);
            if previous == ACTIVITY_PAUSED || previous == ACTIVITY_DONE_GC {
                unsafe { unpauseTimer() };
            }
        }
        ACTIVITY_INACTIVE => {}
        _ => {
            set_recent_activity(ACTIVITY_YES);
        }
    }
}

/// Complete an idle-GC scheduling cycle.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIdleGcDone(deadlock_detect: bool) {
    match recent_activity() {
        ACTIVITY_INACTIVE if deadlock_detect => {
            set_recent_activity(ACTIVITY_DONE_GC);
            unsafe { pauseTimer() };
        }
        ACTIVITY_INACTIVE | ACTIVITY_MAYBE_NO => {
            set_recent_activity(ACTIVITY_YES);
        }
        _ => {}
    }
}
