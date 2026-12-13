#![no_std]

use core::ffi::{c_char, c_int, c_void};
#[cfg(ghc_rts_threaded)]
use core::ptr::null;
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("TASK_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    fn stgMallocBytes(size: usize, description: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn errorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
    fn stg_exit(code: c_int) -> !;
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" {
    fn pthread_key_create(key: *mut u32, destructor: *const c_void) -> c_int;
    fn pthread_getspecific(key: u32) -> *mut c_void;
    fn pthread_setspecific(key: u32, value: *const c_void) -> c_int;
    fn pthread_self() -> usize;
    fn interruptOSThread(thread: usize);
    fn pthread_cond_init(cond: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_cond_destroy(cond: *mut c_void) -> c_int;
    fn pthread_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
}

#[unsafe(no_mangle)]
pub static mut all_tasks: *mut c_void = null_mut();
#[unsafe(no_mangle)]
pub static mut taskCount: u32 = 0;
#[unsafe(no_mangle)]
pub static mut workerCount: u32 = 0;
#[unsafe(no_mangle)]
pub static mut currentWorkerCount: u32 = 0;
#[unsafe(no_mangle)]
pub static mut peakWorkerCount: u32 = 0;

#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub static mut my_task: *mut c_void = null_mut();

static TASKS_INITIALIZED: AtomicBool = AtomicBool::new(false);
static TASKS_LOCK: AtomicBool = AtomicBool::new(false);

#[cfg(ghc_rts_threaded)]
static TASK_KEY_INITIALIZED: AtomicBool = AtomicBool::new(false);
#[cfg(ghc_rts_threaded)]
static mut TASK_KEY: u32 = 0;

struct TaskLock;

impl TaskLock {
    fn acquire() -> Self {
        while TASKS_LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for TaskLock {
    fn drop(&mut self) {
        TASKS_LOCK.store(false, Ordering::Release);
    }
}

#[inline]
unsafe fn ptr_at<T>(base: *mut c_void, offset: usize) -> *mut T {
    base.cast::<u8>().wrapping_add(offset).cast()
}

#[inline]
unsafe fn read<T: Copy>(base: *mut c_void, offset: usize) -> T {
    unsafe { ptr_at::<T>(base, offset).read() }
}

#[inline]
unsafe fn write<T>(base: *mut c_void, offset: usize, value: T) {
    unsafe { ptr_at::<T>(base, offset).write(value) }
}

// Note [Bound Task ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Each calling OS thread owns its Task and InCall stack. The task-list lock
// protects list links and counters. A Task stays in the list after exit until
// freeMyTask or manager shutdown releases it.

#[cfg(ghc_rts_threaded)]
fn task_key() -> u32 {
    if !TASK_KEY_INITIALIZED.load(Ordering::Acquire) {
        let _guard = TaskLock::acquire();
        if !TASK_KEY_INITIALIZED.load(Ordering::Relaxed) {
            let mut key = 0u32;
            if unsafe { pthread_key_create(&raw mut key, null()) } != 0 {
                unsafe { barf(c"pthread_key_create failed for RTS Task".as_ptr()) };
            }
            unsafe { TASK_KEY = key };
            TASK_KEY_INITIALIZED.store(true, Ordering::Release);
        }
    }
    unsafe { TASK_KEY }
}

#[inline]
unsafe fn my_task_ptr() -> *mut c_void {
    #[cfg(ghc_rts_threaded)]
    {
        unsafe { pthread_getspecific(task_key()) }
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        unsafe { my_task }
    }
}

#[inline]
unsafe fn set_my_task(task: *mut c_void) {
    #[cfg(ghc_rts_threaded)]
    {
        if unsafe { pthread_setspecific(task_key(), task) } != 0 {
            unsafe { barf(c"pthread_setspecific failed for RTS Task".as_ptr()) };
        }
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        unsafe { my_task = task };
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn init_task_sync(task: *mut c_void) {
    unsafe {
        if pthread_cond_init(ptr_at(task, TASK_COND), null()) != 0
            || pthread_mutex_init(ptr_at(task, TASK_LOCK), null()) != 0
        {
            barf(c"pthread Task synchronization initialization failed".as_ptr());
        }
        write(task, TASK_ID, pthread_self());
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn init_task_sync(_task: *mut c_void) {}

#[cfg(ghc_rts_threaded)]
unsafe fn close_task_sync(task: *mut c_void) {
    unsafe {
        pthread_cond_destroy(ptr_at(task, TASK_COND));
        pthread_mutex_destroy(ptr_at(task, TASK_LOCK));
    }
}

#[cfg(not(ghc_rts_threaded))]
unsafe fn close_task_sync(_task: *mut c_void) {}

unsafe fn free_incall_chain(mut entry: *mut c_void, link_offset: usize) {
    while !entry.is_null() {
        let next = unsafe { read::<*mut c_void>(entry, link_offset) };
        unsafe { stgFree(entry) };
        entry = next;
    }
}

unsafe fn free_task(task: *mut c_void) {
    unsafe {
        close_task_sync(task);
        free_incall_chain(read(task, TASK_INCALL), INCALL_PREV_STACK);
        free_incall_chain(read(task, TASK_SPARE), INCALL_NEXT);
        stgFree(task);
    }
}

unsafe fn new_task(worker: bool) -> *mut c_void {
    let alloc_size = TASK_SIZE.div_ceil(64) * 64;
    let task = unsafe { stgMallocBytes(alloc_size, c"newTask".as_ptr()) };
    unsafe {
        write_bytes(task, 0, alloc_size);
        init_task_sync(task);
        write(task, TASK_WORKER, worker);
        write(task, TASK_STOPPED, true);
        write(task, TASK_PREFERRED, -1i32);
        let _guard = TaskLock::acquire();
        let head = all_tasks;
        write(task, TASK_ALL_NEXT, head);
        if !head.is_null() {
            write(head, TASK_ALL_PREV, task);
        }
        all_tasks = task;
        taskCount = taskCount.wrapping_add(1);
        if worker {
            workerCount = workerCount.wrapping_add(1);
            currentWorkerCount = currentWorkerCount.wrapping_add(1);
            peakWorkerCount = peakWorkerCount.max(currentWorkerCount);
        }
    }
    task
}

unsafe fn new_incall(task: *mut c_void) {
    unsafe {
        let spare = read::<*mut c_void>(task, TASK_SPARE);
        let incall = if spare.is_null() {
            stgMallocBytes(INCALL_SIZE, c"newInCall".as_ptr())
        } else {
            write(task, TASK_SPARE, read::<*mut c_void>(spare, INCALL_NEXT));
            let count = read::<u32>(task, TASK_N_SPARE);
            write(task, TASK_N_SPARE, count - 1);
            spare
        };
        write_bytes(incall, 0, INCALL_SIZE);
        write(incall, INCALL_TASK, task);
        write(
            incall,
            INCALL_PREV_STACK,
            read::<*mut c_void>(task, TASK_INCALL),
        );
        write(task, TASK_INCALL, incall);
    }
}

/// Initialize bound Task ownership for this RTS instance.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initTaskManager() {
    if !TASKS_INITIALIZED.swap(true, Ordering::AcqRel) {
        #[cfg(ghc_rts_threaded)]
        let _ = task_key();
        let _guard = TaskLock::acquire();
        unsafe {
            taskCount = 0;
            workerCount = 0;
            currentWorkerCount = 0;
            peakWorkerCount = 0;
        }
    }
}

/// Return the Task owned by the current OS thread, creating one if needed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn getMyTask() -> *mut c_void {
    let task = unsafe { my_task_ptr() };
    if !task.is_null() {
        return task;
    }
    let task = unsafe { new_task(false) };
    unsafe { set_my_task(task) };
    task
}

/// Return the current Task without creating one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_current_task() -> *mut c_void {
    unsafe { my_task_ptr() }
}

/// Interrupt a worker while its Haskell thread is in a foreign call.
///
/// # Safety
///
/// `task` must be a live worker Task. Its InCall must hold a suspended TSO.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interruptWorkerTask(task: *mut c_void) {
    unsafe {
        let incall = read::<*mut c_void>(task, TASK_INCALL);
        let suspended = read::<*mut c_void>(incall, INCALL_SUSPENDED_TSO);
        let thread = read::<usize>(task, TASK_ID);
        if suspended.is_null() || thread == pthread_self() {
            barf(c"interruptWorkerTask: invalid worker Task".as_ptr());
        }
        interruptOSThread(thread);
    }
}

/// Create a worker Task before its OS thread starts.
///
/// The caller must hold the target capability lock until it assigns the
/// worker to that capability.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_new_worker_task() -> *mut c_void {
    let task = unsafe { new_task(true) };
    unsafe { write(task, TASK_STOPPED, false) };
    task
}

/// Install the worker Task on its new OS thread and create its InCall.
///
/// # Safety
///
/// `task` must be a live worker Task. Its creator must complete the Task
/// fields before it releases the Task lock.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_bind_worker_task(task: *mut c_void) {
    unsafe {
        set_my_task(task);
        new_incall(task);
    }
}

/// Remove a stopped worker from the Task list and release its storage.
///
/// # Safety
///
/// `task` must be the current OS thread's worker Task. The caller must hold
/// the capability lock until this function returns.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn workerTaskStop(task: *mut c_void) {
    unsafe {
        if my_task_ptr() != task || read::<usize>(task, TASK_ID) != pthread_self() {
            barf(c"workerTaskStop: wrong OS thread".as_ptr());
        }
        {
            let _guard = TaskLock::acquire();
            let previous = read::<*mut c_void>(task, TASK_ALL_PREV);
            let next = read::<*mut c_void>(task, TASK_ALL_NEXT);
            if previous.is_null() {
                all_tasks = next;
            } else {
                write(previous, TASK_ALL_NEXT, next);
            }
            if !next.is_null() {
                write(next, TASK_ALL_PREV, previous);
            }
            currentWorkerCount -= 1;
        }
        set_my_task(null_mut());
        free_task(task);
    }
}

/// Enter one bound in-call for the current OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newBoundTask() -> *mut c_void {
    if !TASKS_INITIALIZED.load(Ordering::Acquire) {
        unsafe {
            errorBelch(c"newBoundTask: RTS is not initialised; call hs_init() first".as_ptr());
            stg_exit(1);
        }
    }
    let task = unsafe { getMyTask() };
    unsafe {
        write(task, TASK_STOPPED, false);
        new_incall(task);
    }
    task
}

/// Leave the most recent bound in-call of the current OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitMyTask() {
    let task = unsafe { my_task_ptr() };
    if task.is_null() {
        unsafe { barf(c"exitMyTask: no current Task".as_ptr()) };
    }
    #[cfg(ghc_rts_threaded)]
    if unsafe { read::<usize>(task, TASK_ID) } != unsafe { pthread_self() } {
        unsafe { barf(c"exitMyTask: wrong OS thread".as_ptr()) };
    }
    unsafe {
        let incall = read::<*mut c_void>(task, TASK_INCALL);
        if incall.is_null() {
            barf(c"exitMyTask: no active InCall".as_ptr());
        }
        write(incall, INCALL_TSO, null_mut::<c_void>());
        let previous = read::<*mut c_void>(incall, INCALL_PREV_STACK);
        write(task, TASK_INCALL, previous);
        let spare_count = read::<u32>(task, TASK_N_SPARE);
        if spare_count >= 8 {
            stgFree(incall);
        } else {
            write(incall, INCALL_NEXT, read::<*mut c_void>(task, TASK_SPARE));
            write(task, TASK_SPARE, incall);
            write(task, TASK_N_SPARE, spare_count + 1);
        }
        if previous.is_null() {
            write(task, TASK_STOPPED, true);
        }
    }
}

/// Free a stopped bound Task owned by the current OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeMyTask() {
    let task = unsafe { my_task_ptr() };
    if task.is_null() {
        return;
    }
    unsafe {
        if !read::<bool>(task, TASK_STOPPED) {
            errorBelch(c"freeMyTask() called, but the Task is not stopped; ignoring".as_ptr());
            return;
        }
        if read::<bool>(task, TASK_WORKER) {
            errorBelch(c"freeMyTask() called on a worker; ignoring".as_ptr());
            return;
        }
        let _guard = TaskLock::acquire();
        let previous = read::<*mut c_void>(task, TASK_ALL_PREV);
        let next = read::<*mut c_void>(task, TASK_ALL_NEXT);
        if previous.is_null() {
            all_tasks = next;
        } else {
            write(previous, TASK_ALL_NEXT, next);
        }
        if !next.is_null() {
            write(next, TASK_ALL_PREV, previous);
        }
        taskCount -= 1;
        set_my_task(null_mut());
        free_task(task);
    }
}

/// Free stopped Tasks and return the number of Tasks still running.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeTaskManager() -> u32 {
    let current = unsafe { my_task_ptr() };
    let _guard = TaskLock::acquire();
    let mut running = 0u32;
    let mut task = unsafe { all_tasks };
    while !task.is_null() {
        let next = unsafe { read::<*mut c_void>(task, TASK_ALL_NEXT) };
        if unsafe { read::<bool>(task, TASK_STOPPED) } {
            if current == task {
                unsafe { set_my_task(null_mut()) };
            }
            unsafe { free_task(task) };
        } else {
            running += 1;
        }
        task = next;
    }
    unsafe { all_tasks = null_mut() };
    TASKS_INITIALIZED.store(false, Ordering::Release);
    running
}

// Note [Task list across fork]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The parent holds the task-list lock while it forks. The child has one OS
// thread. It resets the lock and releases the Tasks owned by missing threads.

/// Stop changes to the Task list before a process fork.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_task_fork_prepare() {
    while TASKS_LOCK
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

/// Resume Task-list changes in the parent after a process fork.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_task_fork_parent() {
    TASKS_LOCK.store(false, Ordering::Release);
}

/// Remove Tasks whose OS threads do not exist in the fork child.
///
/// # Safety
///
/// `keep` must be the current bound Task. In threaded ways, the parent
/// must call `ghc_rust_task_fork_prepare` before it forks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_task_fork_child(keep: *mut c_void) {
    unsafe {
        TASKS_LOCK.store(false, Ordering::Release);
        #[cfg(ghc_rts_threaded)]
        {
            if pthread_mutex_init(ptr_at(keep, TASK_LOCK), null()) != 0 {
                barf(c"forkProcess: surviving Task lock reset failed".as_ptr());
            }
            write(keep, TASK_ID, pthread_self());
        }
        let _guard = TaskLock::acquire();
        let mut task = all_tasks;
        while !task.is_null() {
            let next = read::<*mut c_void>(task, TASK_ALL_NEXT);
            if task != keep {
                #[cfg(ghc_rts_threaded)]
                if pthread_cond_init(ptr_at(task, TASK_COND), null()) != 0
                    || pthread_mutex_init(ptr_at(task, TASK_LOCK), null()) != 0
                {
                    barf(c"forkProcess: dead Task sync reset failed".as_ptr());
                }
                free_task(task);
            }
            task = next;
        }
        all_tasks = keep;
        write(keep, TASK_ALL_NEXT, null_mut::<c_void>());
        write(keep, TASK_ALL_PREV, null_mut::<c_void>());
        taskCount = 1;
        workerCount = 0;
        currentWorkerCount = 0;
        peakWorkerCount = 0;
    }
}
