use core::ffi::{c_char, c_int, c_void};
use core::num::NonZeroU32;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("RTS_API_LAYOUT_RS"));

unsafe extern "C" {
    fn freeMyTask();
    fn createGenThread(cap: *mut c_void, stack_size: usize, closure: *mut c_void) -> *mut c_void;
    fn createIOThread(cap: *mut c_void, stack_size: usize, closure: *mut c_void) -> *mut c_void;
    fn createStrictIOThread(
        cap: *mut c_void,
        stack_size: usize,
        closure: *mut c_void,
    ) -> *mut c_void;
    fn scheduleWaitThread(tso: *mut c_void, result: *mut *mut c_void, cap: *mut *mut c_void);
    #[cfg(ghc_rts_profiling)]
    fn rts_apply(cap: *mut c_void, function: *mut c_void, argument: *mut c_void) -> *mut c_void;
    fn waitForCapability(cap: *mut *mut c_void, task: *mut c_void);
    fn newBoundTask() -> *mut c_void;
    fn exitMyTask();
    fn stgMallocBytes(size: usize, description: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn allocate(cap: *mut c_void, words: usize) -> *mut u8;
    #[cfg(ghc_rts_profiling)]
    fn rts_mkPtr(cap: *mut c_void, pointer: *mut c_void) -> *mut c_void;
    fn setThreadAffinity(capability: u32, count: u32);
    fn setThreadNode(node: u32);
    fn performTryPutMVar(cap: *mut c_void, mvar: *mut c_void, value: *mut c_void) -> bool;
    fn freeStablePtr(mvar: *mut c_void);
    fn getStablePtr(value: *mut c_void) -> *mut c_void;
    fn deRefStablePtr(handle: *mut c_void) -> *mut c_void;
    fn getMyTask() -> *mut u8;
    fn releaseCapability(cap: *mut c_void);
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
    static mut capabilities: *mut *mut c_void;
    static enabled_capabilities: u32;
    fn threadStableNameTable(
        callback: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
        user: *mut c_void,
    );
    fn threadStablePtrTable(
        callback: unsafe extern "C" fn(*mut c_void, *mut *mut c_void),
        user: *mut c_void,
    );
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
    fn rts_unlock(cap: *mut c_void);
    fn shutdownThread() -> !;
}

#[cfg(not(ghc_rts_profiling))]
unsafe extern "C" {
    static stg_ap_2_upd_info: u8;
    static stg_CHARLIKE_closure: u8;
    static stg_INTLIKE_closure: u8;
}

type ThreadCreator = unsafe extern "C" fn(*mut c_void, usize, *mut c_void) -> *mut c_void;

// The C creator allocates the TSO. Rust writes its stack frame. The scheduler
// can replace the capability in `cap`, so Rust reads it before creation.
unsafe fn eval(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
    create: ThreadCreator,
) {
    unsafe {
        let tso = create(cap.read(), stack_size, closure);
        scheduleWaitThread(tso, result, cap);
    }
}

core::arch::global_asm!(
    ".hidden ghc_rust_rts_eval_gen",
    ".hidden ghc_rust_rts_eval_strict_io",
    ".hidden ghc_rust_rts_eval_lazy_io",
    ".hidden ghc_rust_rts_eval_incall",
    ".hidden ghc_rust_rts_eval_stable_io",
    ".hidden ghc_rust_rts_list_threads",
    ".hidden ghc_rust_rts_lock",
    ".hidden ghc_rust_rts_unlock",
    ".hidden ghc_rust_rts_pause_token_capability",
    ".hidden ghc_rust_rts_pause",
    ".hidden ghc_rust_rts_resume",
    ".hidden ghc_rust_rts_is_paused",
    ".hidden ghc_rust_rts_list_misc_roots",
    ".hidden ghc_rust_rts_make_boxed",
    ".hidden ghc_rust_rts_make_application",
    ".hidden ghc_rust_rts_make_string",
    ".hidden ghc_rust_rts_set_incall_capability",
    ".hidden ghc_rust_rts_pin_numa_node",
    ".hidden ghc_rust_rts_push_gen",
    ".hidden ghc_rust_rts_push_io",
    ".hidden ghc_rust_rts_push_strict_io",
    ".hidden ghc_rust_rts_get_sched_status",
    ".hidden ghc_rust_rts_check_sched_status",
);

/*
Note [Scheduler status API]
~~~~~~~~~~~~~~~~~~~~~~~~~~~
C finds the status in the current task. Rust reads it and handles each
outcome. On a threaded interruption, release the capability before ending
the OS thread. The C caller checks the enum values at compile time.
*/

/// Read the scheduler status from the current task.
///
/// # Safety
///
/// `status` points to a live scheduler status in the current task.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_get_sched_status(status: *const i32) -> i32 {
    unsafe { status.read() }
}

/// Report a failed scheduler result and terminate as the C API requires.
///
/// # Safety
///
/// `site` is a valid C string. `cap` and `status` belong to the current task.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_check_sched_status(
    site: *const c_char,
    cap: *mut c_void,
    status: *const i32,
    threaded: bool,
) {
    match unsafe { status.read() } {
        0 => unsafe {
            errorBelch(c"%s: no status, not ok".as_ptr(), site);
            stg_exit(1);
        },
        1 => {}
        2 => unsafe {
            errorBelch(c"%s: uncaught exception".as_ptr(), site);
            stg_exit(1);
        },
        3 => unsafe {
            errorBelch(c"%s: interrupted".as_ptr(), site);
            if threaded {
                rts_unlock(cap);
                shutdownThread();
            } else {
                stg_exit(1);
            }
        },
        4 => unsafe {
            errorBelch(c"%s: out of memory".as_ptr(), site);
            stg_exit(1);
        },
        other => unsafe {
            errorBelch(
                c"%s: SchedulerStatus code (%d) unknown".as_ptr(),
                site,
                other,
            );
            stg_exit(1);
        },
    }
}

unsafe fn push(slot: *mut *mut usize, value: *const c_void) {
    unsafe {
        let next = slot.read().sub(1);
        slot.write(next);
        next.cast::<*const c_void>().write(value);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_push_gen(
    sp: *mut *mut usize,
    closure: *mut c_void,
    enter: *const c_void,
) {
    unsafe {
        push(sp, closure);
        push(sp, enter);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_push_io(
    sp: *mut *mut usize,
    closure: *mut c_void,
    ap_v: *const c_void,
    enter: *const c_void,
) {
    unsafe {
        push(sp, ap_v);
        push(sp, closure);
        push(sp, enter);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_push_strict_io(
    sp: *mut *mut usize,
    closure: *mut c_void,
    force_io: *const c_void,
    ap_v: *const c_void,
    enter: *const c_void,
) {
    unsafe {
        push(sp, force_io);
        push(sp, ap_v);
        push(sp, closure);
        push(sp, enter);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_eval_gen(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
) {
    unsafe { eval(cap, closure, result, stack_size, createGenThread) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_eval_strict_io(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
) {
    unsafe { eval(cap, closure, result, stack_size, createStrictIOThread) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_eval_lazy_io(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
) {
    unsafe { eval(cap, closure, result, stack_size, createIOThread) };
}

/// Evaluate an incall and lock its thread when the task has explicit affinity.
///
/// # Safety
///
/// The capability and closure are live. `flags_offset` selects `StgTSO.flags`.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_eval_incall(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
    lock_thread: bool,
    flags_offset: usize,
    locked_flag: u32,
) {
    unsafe {
        let tso = createStrictIOThread(cap.read(), stack_size, closure);
        if lock_thread {
            let flags = tso.byte_add(flags_offset).cast::<u32>();
            flags.write(flags.read() | locked_flag);
        }
        scheduleWaitThread(tso, result, cap);
    }
}

/// Evaluate a stable-pointer action after C dereferences it.
///
/// # Safety
///
/// The capability, closure, and result are valid. `flags_offset` selects
/// `StgTSO.flags`. A non-null `run_main` is a live Haskell function closure.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_eval_stable_io(
    cap: *mut *mut c_void,
    closure: *mut c_void,
    result: *mut *mut c_void,
    stack_size: usize,
    run_main: *mut c_void,
    flags_offset: usize,
    flags_mask: u32,
) {
    unsafe {
        let action = if run_main.is_null() {
            closure
        } else {
            rts_apply(cap.read(), run_main, closure)
        };
        let tso = createStrictIOThread(cap.read(), stack_size, action);
        let flags = tso.byte_add(flags_offset).cast::<u32>();
        flags.write(flags.read() | flags_mask);
        scheduleWaitThread(tso, result, cap);
    }
}

/// Visit each thread in a paused generation list.
///
/// # Safety
///
/// The list stays valid while the RTS is paused. `link_offset` selects
/// `StgTSO.global_link`. The callback must obey the paused RTS API rules.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_list_threads(
    mut head: *mut c_void,
    end: *mut c_void,
    link_offset: usize,
    callback: unsafe extern "C" fn(*mut c_void, *mut c_void),
    user: *mut c_void,
) {
    unsafe {
        while head != end {
            callback(user, head);
            head = head.byte_add(link_offset).cast::<*mut c_void>().read();
        }
    }
}

#[repr(C)]
struct PutMVar {
    mvar: *mut c_void,
    value: *mut c_void,
    link: *mut PutMVar,
}

/*
Note [External putMVar ownership]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The caller transfers its MVar stable pointer to the RTS. Rust creates a stable
pointer for the value before it enters the capability lock. It releases both
handles after an immediate putMVar. When the capability is busy, Rust stores
both handles in the deferred queue. The scheduler releases both handles after
it processes the entry. See Note [Native external putMVar queue] in
schedule_helpers_native.rs.
*/

/// Try to put the unit value into an MVar from an external thread.
///
/// # Safety
/// `mvar` is a live stable pointer. The caller transfers its ownership.
#[unsafe(no_mangle)]
unsafe extern "C" fn hs_try_putmvar(capability: c_int, mvar: *mut c_void) {
    let unit = unsafe { super::hs_iface::closure(super::hs_iface::UNIT_CLOSURE) }
        .map_addr(|addr| addr | 1);
    unsafe { hs_try_putmvar_with_value(capability, mvar, unit) };
}

/// Try to put a value into an MVar from an external thread.
///
/// # Safety
/// `mvar` is a live stable pointer. The caller transfers its ownership.
/// `value` is a live Haskell closure.
#[unsafe(no_mangle)]
unsafe extern "C" fn hs_try_putmvar_with_value(
    capability: c_int,
    mvar: *mut c_void,
    value: *mut c_void,
) {
    unsafe {
        let task = getMyTask();
        let preferred = task.add(TASK_PREFERRED).cast::<c_int>().read();
        let requested = if capability >= 0 {
            capability
        } else {
            preferred.max(0)
        };
        let enabled = AtomicU32::from_ptr((&raw const enabled_capabilities).cast_mut())
            .load(Ordering::Relaxed);
        let Some(enabled) = NonZeroU32::new(enabled) else {
            barf(c"hs_try_putmvar: no enabled capabilities".as_ptr());
        };
        let cap = AtomicPtr::from_ptr(capabilities.add((requested as u32 % enabled) as usize))
            .load(Ordering::Relaxed);

        if !cfg!(ghc_rts_threaded) {
            let target = deRefStablePtr(mvar);
            let _ = performTryPutMVar(cap, target, value);
            freeStablePtr(mvar);
            return;
        }

        let value_ptr = getStablePtr(value);
        let running = AtomicPtr::from_ptr(cap.byte_add(CAP_RUNNING_TASK).cast::<*mut c_void>());
        let task_cap = task.add(TASK_CAP).cast::<*mut c_void>();
        if pthread_mutex_lock(cap.byte_add(CAP_LOCK)) != 0 {
            barf(c"hs_try_putmvar: capability lock failed".as_ptr());
        }
        if running.load(Ordering::Relaxed).is_null() {
            running.store(task.cast(), Ordering::Relaxed);
            let old_cap = task_cap.read();
            task_cap.write(cap);
            if pthread_mutex_unlock(cap.byte_add(CAP_LOCK)) != 0 {
                barf(c"hs_try_putmvar: capability unlock failed".as_ptr());
            }

            let target = deRefStablePtr(mvar);
            let _ = performTryPutMVar(cap, target, deRefStablePtr(value_ptr));
            freeStablePtr(mvar);
            freeStablePtr(value_ptr);
            releaseCapability(cap);
            task_cap.write(old_cap);
        } else {
            let entry = stgMallocBytes(core::mem::size_of::<PutMVar>(), c"hs_try_putmvar".as_ptr())
                .cast::<PutMVar>();
            let queue = cap.byte_add(CAP_PUT_MVARS).cast::<*mut PutMVar>();
            let head = AtomicPtr::from_ptr(queue).load(Ordering::Relaxed);
            entry.write(PutMVar {
                mvar,
                value: value_ptr,
                link: head,
            });
            AtomicPtr::from_ptr(queue).store(entry, Ordering::Relaxed);
            if pthread_mutex_unlock(cap.byte_add(CAP_LOCK)) != 0 {
                barf(c"hs_try_putmvar: capability unlock failed".as_ptr());
            }
        }
    }
}

/// Acquire a capability for a bound task.
///
/// # Safety
///
/// `task` belongs to the calling OS thread. C has created its in-call frame.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_lock(
    task: *mut c_void,
    running_finalizers: bool,
    already_paused: bool,
) -> *mut c_void {
    unsafe {
        if running_finalizers {
            errorBelch(
                c"error: a C finalizer called back into Haskell.\n   This was previously allowed, but is disallowed in GHC 6.10.2 and later.\n   To create finalizers that may call back into Haskell, use\n   Foreign.Concurrent.newForeignPtr instead of Foreign.newForeignPtr."
                    .as_ptr(),
            );
            stg_exit(1);
        }
        if already_paused {
            errorBelch(
                c"error: rts_lock: The RTS is already paused by this thread.\n   There is no need to call rts_lock if you have already called rts_pause."
                    .as_ptr(),
            );
            stg_exit(1);
        }
        let mut cap = core::ptr::null_mut();
        waitForCapability(&mut cap, task);
        cap
    }
}

/// Release a capability and exit the bound task while the capability lock is held.
///
/// # Safety
///
/// C checked capability ownership. Each callback uses the lock and release
/// operation for this RTS way.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_unlock(
    cap: *mut c_void,
    acquire: unsafe extern "C" fn(*mut c_void),
    release_cap: unsafe extern "C" fn(*mut c_void, bool),
    release: unsafe extern "C" fn(*mut c_void),
) {
    unsafe {
        acquire(cap);
        release_cap(cap, false);
        exitMyTask();
        release(cap);
    }
}

/*
Note [RTS pause ownership]
~~~~~~~~~~~~~~~~~~~~~~~~~~
The public Rust entry point finds the current task and passes the nonmoving
mark barrier. This function checks pause preconditions, holds the barrier,
stops all capabilities, and publishes the pausing task with a relaxed atomic
store. The atomic state supports concurrent state queries. Capability stop and
release maintain scheduler ownership. The entry point passes the threaded
functions so this Rust object can link into nonthreaded RTS libraries.
*/

/// Read the capability stored in a pause token.
///
/// # Safety
///
/// `token` points to a live pause token allocated by the RTS.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_pause_token_capability(token: *const *mut c_void) -> *mut c_void {
    unsafe { token.read() }
}

/// Pause the threaded RTS after checking the caller and blocking marking.
///
/// # Safety
///
/// `task` is current. The two slots are live. `block_mark` blocks concurrent
/// marking and `stop_all` stops every capability before publication.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_pause(
    task: *mut c_void,
    pausing_task: *mut *mut c_void,
    task_cap_slot: *mut *mut c_void,
    owns_cap: bool,
    in_haskell: bool,
    block_mark: unsafe extern "C" fn(),
    stop_all: unsafe extern "C" fn(*mut *mut c_void, *mut c_void) -> u32,
) -> *mut c_void {
    unsafe {
        if AtomicPtr::from_ptr(pausing_task).load(Ordering::Relaxed) == task {
            errorBelch(c"error: rts_pause: This thread has already paused the RTS.".as_ptr());
            stg_exit(1);
        }
        if owns_cap {
            if in_haskell {
                errorBelch(
                    c"error: rts_pause: attempting to pause via an unsafe FFI call.\n   Perhaps a 'foreign import unsafe' should be 'safe'?"
                        .as_ptr(),
                );
            } else {
                errorBelch(
                    c"error: rts_pause: attempting to pause from a Task that owns a capability.\n   Have you already acquired a capability e.g. with rts_lock?"
                        .as_ptr(),
                );
            }
            stg_exit(1);
        }
        block_mark();
        let bound_task = newBoundTask();
        stop_all(task_cap_slot, bound_task);
        AtomicPtr::from_ptr(pausing_task).store(bound_task, Ordering::Relaxed);
        let token = stgMallocBytes(core::mem::size_of::<*mut c_void>(), c"rts_pause".as_ptr());
        token.cast::<*mut c_void>().write(task_cap_slot.read());
        token
    }
}

/// Resume a threaded RTS that the current task paused.
///
/// # Safety
///
/// C has checked that `task` owns every capability. The token is live.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_resume(
    task: *mut c_void,
    pausing_task: *mut *mut c_void,
    token: *mut c_void,
    n_caps: u32,
    release_all: unsafe extern "C" fn(u32, *mut c_void, *mut c_void),
) {
    unsafe {
        AtomicPtr::from_ptr(pausing_task).store(core::ptr::null_mut(), Ordering::Relaxed);
        release_all(n_caps, core::ptr::null_mut(), task);
        exitMyTask();
        stgFree(token);
    }
}

/// Report whether any task paused the threaded RTS.
///
/// # Safety
///
/// `pausing_task` points to the RTS pause state.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_is_paused(pausing_task: *const *mut c_void) -> bool {
    unsafe {
        !AtomicPtr::from_ptr(pausing_task.cast_mut())
            .load(Ordering::Relaxed)
            .is_null()
    }
}

struct RootVisitor {
    callback: unsafe extern "C" fn(*mut c_void, *mut c_void),
    user: *mut c_void,
}

unsafe extern "C" fn visit_misc_root(context: *mut c_void, slot: *mut *mut c_void) {
    unsafe {
        let visitor = &*context.cast::<RootVisitor>();
        (visitor.callback)(visitor.user, slot.read());
    }
}

/// Visit stable-name and stable-pointer roots while C holds the RTS pause.
///
/// # Safety
///
/// The callback must obey the paused RTS API rules.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_list_misc_roots(
    callback: unsafe extern "C" fn(*mut c_void, *mut c_void),
    user: *mut c_void,
) {
    let mut visitor = RootVisitor { callback, user };
    unsafe {
        threadStableNameTable(visit_misc_root, (&mut visitor as *mut RootVisitor).cast());
        threadStablePtrTable(visit_misc_root, (&mut visitor as *mut RootVisitor).cast());
    }
}

/*
Note [RTS constructor allocation]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The native nonprofiling constructor has one header word and one payload
word. The cached Char and Int closures use the same two-word stride. An
application has two header words and two payload words. The RTS allocator
owns the heap. Rust stores the info pointer with relaxed atomic order, as
SET_HDR does in C.
*/

/// Allocate a boxed value or return its precomputed closure.
///
/// # Safety
///
/// `cap` owns the allocation capability. `value` points to at most one word
/// of initialized bytes. `cached`, when non-null, is a static closure.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_make_boxed(
    cap: *mut c_void,
    info: *const c_void,
    value: *const c_void,
    value_size: usize,
    cached: *mut c_void,
) -> *mut c_void {
    unsafe {
        let closure = if cached.is_null() {
            let closure = allocate(cap, 2);
            AtomicPtr::from_ptr(closure.cast::<*mut c_void>())
                .store(info.cast_mut(), Ordering::Relaxed);
            core::ptr::copy_nonoverlapping(
                value.cast::<u8>(),
                closure.add(core::mem::size_of::<usize>()),
                value_size,
            );
            closure.cast::<c_void>()
        } else {
            cached
        };
        closure.map_addr(|address| address | 1)
    }
}

#[cfg(not(ghc_rts_profiling))]
unsafe fn make_scalar<T>(cap: *mut c_void, info_index: usize, value: T) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(info_index),
            (&raw const value).cast(),
            core::mem::size_of::<T>(),
            core::ptr::null_mut(),
        )
    }
}

/// Allocate an application thunk with its function and argument.
///
/// # Safety
///
/// `cap` owns the allocation capability. `function` and `argument` are live
/// Haskell closures. `info` names the application thunk info table.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_make_application(
    cap: *mut c_void,
    function: *mut c_void,
    argument: *mut c_void,
    info: *const c_void,
) -> *mut c_void {
    unsafe {
        let thunk = allocate(cap, 4);
        AtomicPtr::from_ptr(thunk.cast::<*mut c_void>()).store(info.cast_mut(), Ordering::Relaxed);
        let payload = thunk
            .add(2 * core::mem::size_of::<usize>())
            .cast::<*mut c_void>();
        payload.write(function);
        payload.add(1).write(argument);
        thunk.cast()
    }
}

/// Build a Haskell string from a C string pointer.
///
/// # Safety
///
/// `cap` owns the allocation capability. `text` remains valid until the
/// resulting Haskell expression evaluates it.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_make_string(
    cap: *mut c_void,
    text: *mut c_char,
    unpack: *mut c_void,
) -> *mut c_void {
    unsafe { rts_apply(cap, unpack, rts_mkPtr(cap, text.cast())) }
}

// The first native compiler build uses the nonprofiling RTS. These entries
// use its one-word constructor header and two-word thunk header.
#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkChar(cap: *mut c_void, value: u32) -> *mut c_void {
    let cached = if value <= 255 {
        unsafe {
            (&raw const stg_CHARLIKE_closure)
                .cast::<u8>()
                .add(value as usize * 2 * core::mem::size_of::<usize>())
                .cast_mut()
                .cast()
        }
    } else {
        core::ptr::null_mut()
    };
    let word = value as usize;
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(crate::hs_iface::CZH_INFO),
            (&raw const word).cast(),
            core::mem::size_of::<usize>(),
            cached,
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkInt(cap: *mut c_void, value: isize) -> *mut c_void {
    let cached = if (-16..=255).contains(&value) {
        unsafe {
            (&raw const stg_INTLIKE_closure)
                .cast::<u8>()
                .add((value + 16) as usize * 2 * core::mem::size_of::<usize>())
                .cast_mut()
                .cast()
        }
    } else {
        core::ptr::null_mut()
    };
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(crate::hs_iface::IZH_INFO),
            (&raw const value).cast(),
            core::mem::size_of::<isize>(),
            cached,
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkInt8(cap: *mut c_void, value: i8) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::I8_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkInt16(cap: *mut c_void, value: i16) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::I16_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkPtr(cap: *mut c_void, pointer: *mut c_void) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(crate::hs_iface::PTR_INFO),
            (&raw const pointer).cast(),
            core::mem::size_of::<*mut c_void>(),
            core::ptr::null_mut(),
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkInt32(cap: *mut c_void, value: i32) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(crate::hs_iface::I32_INFO),
            (&raw const value).cast(),
            core::mem::size_of::<i32>(),
            core::ptr::null_mut(),
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkInt64(cap: *mut c_void, value: i64) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::I64_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkWord(cap: *mut c_void, value: usize) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::WZH_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkWord8(cap: *mut c_void, value: u8) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::W8_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkWord16(cap: *mut c_void, value: u16) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::W16_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkWord32(cap: *mut c_void, value: u32) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::W32_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkWord64(cap: *mut c_void, value: u64) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::W64_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkFunPtr(
    cap: *mut c_void,
    value: Option<unsafe extern "C" fn()>,
) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::FUN_PTR_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkFloat(cap: *mut c_void, value: f32) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::FZH_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkDouble(cap: *mut c_void, value: f64) -> *mut c_void {
    unsafe { make_scalar(cap, crate::hs_iface::DZH_INFO, value) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkStablePtr(cap: *mut c_void, handle: *mut c_void) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_boxed(
            cap,
            crate::hs_iface::info(crate::hs_iface::STABLE_PTR_INFO),
            (&raw const handle).cast(),
            core::mem::size_of::<*mut c_void>(),
            core::ptr::null_mut(),
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkBool(_cap: *mut c_void, value: isize) -> *mut c_void {
    unsafe {
        ghc_rust_rts_mk_bool(
            value as i64,
            crate::hs_iface::closure(crate::hs_iface::FALSE_CLOSURE),
            crate::hs_iface::closure(crate::hs_iface::TRUE_CLOSURE),
        )
    }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_mkString(cap: *mut c_void, text: *mut c_char) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_string(
            cap,
            text,
            crate::hs_iface::closure(crate::hs_iface::UNPACK_CSTRING_CLOSURE),
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getInt32(closure: *mut c_void) -> i32 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[inline]
unsafe fn scalar_payload(closure: *mut c_void) -> *const c_void {
    let header_words = if cfg!(ghc_rts_profiling) { 3 } else { 1 };
    unsafe {
        closure
            .map_addr(|address| address & !7)
            .byte_add(header_words * core::mem::size_of::<usize>())
            .cast_const()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getChar(closure: *mut c_void) -> u32 {
    unsafe { read_scalar::<usize>(scalar_payload(closure)) as u32 }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getInt(closure: *mut c_void) -> isize {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getInt8(closure: *mut c_void) -> i8 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getInt16(closure: *mut c_void) -> i16 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getInt64(closure: *mut c_void) -> i64 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getWord(closure: *mut c_void) -> usize {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getWord8(closure: *mut c_void) -> u8 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getWord16(closure: *mut c_void) -> u16 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getWord32(closure: *mut c_void) -> u32 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getWord64(closure: *mut c_void) -> u64 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getFloat(closure: *mut c_void) -> f32 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getDouble(closure: *mut c_void) -> f64 {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getStablePtr(closure: *mut c_void) -> *mut c_void {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getPtr(closure: *mut c_void) -> *mut c_void {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn rts_getFunPtr(closure: *mut c_void) -> Option<unsafe extern "C" fn()> {
    unsafe { read_scalar(scalar_payload(closure)) }
}

#[cfg(not(ghc_rts_profiling))]
#[unsafe(no_mangle)]
unsafe extern "C" fn rts_apply(
    cap: *mut c_void,
    function: *mut c_void,
    argument: *mut c_void,
) -> *mut c_void {
    unsafe {
        ghc_rust_rts_make_application(
            cap,
            function,
            argument,
            (&raw const stg_ap_2_upd_info).cast(),
        )
    }
}

/// Store a task's preferred capability and apply its requested affinity.
///
/// # Safety
///
/// `preferred_slot` belongs to the current task.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_set_incall_capability(
    preferred_slot: *mut c_int,
    preferred: c_int,
    apply_affinity: bool,
    cap_count: u32,
) {
    unsafe {
        preferred_slot.write(preferred);
        if apply_affinity {
            setThreadAffinity(preferred as u32, cap_count);
        }
    }
}

/// Select a task's NUMA node and apply its OS thread placement.
///
/// # Safety
///
/// `node_slot` belongs to the current task. `node_map` has `node_count`
/// entries.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_pin_numa_node(
    node_slot: *mut u32,
    node: c_int,
    node_count: u32,
    node_map: *const u32,
    apply_node: bool,
) {
    let Some(node_count) = core::num::NonZeroU32::new(node_count) else {
        return;
    };
    let selected = (node as u32) % node_count;
    unsafe {
        node_slot.write(selected);
        if apply_node {
            setThreadNode(node_map.add(selected as usize).read());
        }
    }
}

/*
Note [RTS API scalar payloads]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
The C wrapper removes the closure tag and selects the payload for its RTS
way. It passes a word-aligned pointer. Rust reads the declared scalar type.
*/
unsafe fn read_scalar<T: Copy>(payload: *const c_void) -> T {
    unsafe { (payload as *const T).read() }
}

/*
Note [RTS API constructor payloads]
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
C allocates each closure and installs its way-specific header. Rust writes
the payload at the pointer that C supplies. Narrow values write only their
declared width, as the C constructors do.
*/
unsafe fn write_scalar<T>(payload: *mut c_void, value: T) {
    unsafe { (payload as *mut T).write(value) }
}

core::arch::global_asm!(".hidden ghc_rust_rts_write_u8");
core::arch::global_asm!(".hidden ghc_rust_rts_write_u16");
core::arch::global_asm!(".hidden ghc_rust_rts_write_u32");
core::arch::global_asm!(".hidden ghc_rust_rts_write_u64");
core::arch::global_asm!(".hidden ghc_rust_rts_write_float");
core::arch::global_asm!(".hidden ghc_rust_rts_write_double");
core::arch::global_asm!(".hidden ghc_rust_rts_write_pointer");
core::arch::global_asm!(".hidden ghc_rust_rts_write_application");
core::arch::global_asm!(".hidden ghc_rust_rts_mk_bool");
core::arch::global_asm!(".hidden ghc_rust_rts_done");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_done() {
    unsafe { freeMyTask() };
}

/// Release the current bound Task after a foreign RTS call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_done() {
    unsafe { freeMyTask() };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_u8(payload: *mut c_void, value: u8) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_u16(payload: *mut c_void, value: u16) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_u32(payload: *mut c_void, value: u32) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_u64(payload: *mut c_void, value: u64) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_float(payload: *mut c_void, value: f32) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_double(payload: *mut c_void, value: f64) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_pointer(payload: *mut c_void, value: *mut c_void) {
    unsafe { write_scalar(payload, value) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_write_application(
    payload: *mut c_void,
    function: *mut c_void,
    argument: *mut c_void,
) {
    unsafe {
        let slots = payload.cast::<*mut c_void>();
        slots.write(function);
        slots.add(1).write(argument);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_rts_mk_bool(
    value: i64,
    false_closure: *mut c_void,
    true_closure: *mut c_void,
) -> *mut c_void {
    if value == 0 {
        false_closure.map_addr(|address| address | 1)
    } else {
        true_closure.map_addr(|address| address | 2)
    }
}

core::arch::global_asm!(".hidden ghc_rust_rts_get_char");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int8");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int16");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int32");
core::arch::global_asm!(".hidden ghc_rust_rts_get_int64");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word8");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word16");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word32");
core::arch::global_asm!(".hidden ghc_rust_rts_get_word64");
core::arch::global_asm!(".hidden ghc_rust_rts_get_float");
core::arch::global_asm!(".hidden ghc_rust_rts_get_double");
core::arch::global_asm!(".hidden ghc_rust_rts_get_pointer");
core::arch::global_asm!(".hidden ghc_rust_rts_get_bool");

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_char(payload: *const c_void) -> u32 {
    unsafe { read_scalar::<usize>(payload) as u32 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int(payload: *const c_void) -> i64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int8(payload: *const c_void) -> i8 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int16(payload: *const c_void) -> i16 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int32(payload: *const c_void) -> i32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_int64(payload: *const c_void) -> i64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word(payload: *const c_void) -> u64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word8(payload: *const c_void) -> u8 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word16(payload: *const c_void) -> u16 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word32(payload: *const c_void) -> u32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_word64(payload: *const c_void) -> u64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_float(payload: *const c_void) -> f32 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_double(payload: *const c_void) -> f64 {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_rts_get_pointer(payload: *const c_void) -> *mut c_void {
    unsafe { read_scalar(payload) }
}

#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_rts_get_bool(tag: usize, constructor_tag: usize) -> i64 {
    if tag != 0 {
        (tag - 1) as i64
    } else if constructor_tag == 0 {
        0
    } else {
        1
    }
}
