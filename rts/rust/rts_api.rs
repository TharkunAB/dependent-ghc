use core::ffi::{c_char, c_int, c_void};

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
    fn rts_apply(cap: *mut c_void, function: *mut c_void, argument: *mut c_void) -> *mut c_void;
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;
    fn rts_unlock(cap: *mut c_void);
    fn shutdownThread() -> !;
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
    ".hidden ghc_rust_rts_queue_putmvar",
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

/// Link a deferred putMVar request while C holds the capability lock.
///
/// # Safety
///
/// `entry` owns the two supplied fields, and `queue` is the locked queue head.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_rts_queue_putmvar(
    queue: *mut *mut c_void,
    entry: *mut c_void,
    mvar_slot: *mut *mut c_void,
    link_slot: *mut *mut c_void,
    mvar: *mut c_void,
) {
    unsafe {
        mvar_slot.write(mvar);
        link_slot.write(queue.read());
        queue.write(entry);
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
