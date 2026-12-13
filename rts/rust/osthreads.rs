use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::{offset_of, size_of};

unsafe extern "C" {
    fn pthread_condattr_init(attr: *mut c_void) -> c_int;
    fn pthread_condattr_setclock(attr: *mut c_void, clock: c_int) -> c_int;
    fn pthread_condattr_destroy(attr: *mut c_void) -> c_int;
    fn pthread_cond_init(cond: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_cond_destroy(cond: *mut c_void) -> c_int;
    fn pthread_cond_broadcast(cond: *mut c_void) -> c_int;
    fn pthread_cond_signal(cond: *mut c_void) -> c_int;
    fn pthread_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    fn pthread_kill(thread: usize, sig: c_int) -> c_int;
    fn pthread_join(thread: usize, result: *mut *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_create(
        thread: *mut usize,
        attr: *const c_void,
        start: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
        argument: *mut c_void,
    ) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_detach(thread: usize) -> c_int;
    fn pthread_self() -> usize;
    fn sysErrorBelch(format: *const c_char, ...);
    #[cfg(ghc_rts_threaded)]
    fn rts_lock() -> *mut c_void;
    #[cfg(ghc_rts_threaded)]
    fn rts_evalStableIO(cap: *mut *mut c_void, entry: *mut c_void, result: *mut *mut c_void);
    #[cfg(ghc_rts_threaded)]
    fn rts_unlock(cap: *mut c_void);
    #[cfg(ghc_rts_threaded)]
    fn rts_done();
    fn sched_yield() -> c_int;
    fn sched_setaffinity(pid: c_int, size: usize, mask: *const u64) -> c_int;
    fn getNumberOfProcessors() -> u32;
    fn syscall(number: c_long, ...) -> c_long;
}

core::arch::global_asm!(".hidden ghc_rust_condition_init");
core::arch::global_asm!(".hidden ghc_rust_condition_close");
core::arch::global_asm!(".hidden ghc_rust_condition_broadcast");
core::arch::global_asm!(".hidden ghc_rust_condition_signal");
core::arch::global_asm!(".hidden ghc_rust_yield_thread");
core::arch::global_asm!(".hidden ghc_rust_os_thread_id");
core::arch::global_asm!(".hidden ghc_rust_os_thread_is_alive");
core::arch::global_asm!(".hidden ghc_rust_mutex_init");
core::arch::global_asm!(".hidden ghc_rust_mutex_close");
core::arch::global_asm!(".hidden ghc_rust_interrupt_os_thread");
core::arch::global_asm!(".hidden ghc_rust_set_thread_affinity");
core::arch::global_asm!(".hidden ghc_rust_kernel_thread_id");

// Note [Thread exit boundary]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~
// pthread_exit can unwind the native thread stack. Tail-jump to it so the
// unwinder does not cross a Rust frame compiled with panic=abort.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
core::arch::global_asm!(
    r#"
    .text
    .globl shutdownThread
    .type shutdownThread, @function
shutdownThread:
    xorl %edi, %edi
    jmp pthread_exit@PLT
    .size shutdownThread, .-shutdownThread
"#,
    options(att_syntax)
);

/// Initialize a condition variable with a monotonic clock when supported.
/// C owns the attribute storage and the condition variable.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_init(
    cond: *mut c_void,
    attr: *mut c_void,
    monotonic: c_int,
) -> c_int {
    let result = unsafe { pthread_condattr_init(attr) };
    if result != 0 {
        return result;
    }
    let result = unsafe { pthread_condattr_setclock(attr, monotonic) };
    if result != 0 {
        unsafe { pthread_condattr_destroy(attr) };
        return result;
    }
    let result = unsafe { pthread_cond_init(cond, attr) };
    if result != 0 {
        return result;
    }
    unsafe { pthread_condattr_destroy(attr) }
}

/// Close a condition variable after its waiters have left.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_close(cond: *mut c_void) -> c_int {
    unsafe { pthread_cond_destroy(cond) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_broadcast(cond: *mut c_void) -> c_int {
    unsafe { pthread_cond_broadcast(cond) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_signal(cond: *mut c_void) -> c_int {
    unsafe { pthread_cond_signal(cond) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_yield_thread() {
    unsafe { sched_yield() };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_os_thread_id() -> usize {
    unsafe { pthread_self() }
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_os_thread_is_alive() -> bool {
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int {
    unsafe { pthread_mutex_init(mutex, attr) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mutex_close(mutex: *mut c_void) {
    unsafe { pthread_mutex_destroy(mutex) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_interrupt_os_thread(thread: usize, sig: c_int) -> c_int {
    unsafe { pthread_kill(thread, sig) }
}

/// Interrupt a foreign call on the specified OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interruptOSThread(thread: usize) {
    unsafe { pthread_kill(thread, 13) }; // SIGPIPE
}

/// Wait for a joinable OS thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn joinOSThread(thread: usize) {
    let result = unsafe { pthread_join(thread, core::ptr::null_mut()) };
    if result != 0 {
        unsafe { sysErrorBelch(c"joinOSThread: error %d".as_ptr(), result) };
    }
}

/// Release host-thread state after RTS shutdown.
#[unsafe(no_mangle)]
pub extern "C" fn freeThreadingResources() {}

/// Bind this OS thread to a NUMA node when NUMA support is configured.
/// This host configures the RTS without libnuma.
#[unsafe(no_mangle)]
pub extern "C" fn setThreadNode(_node: u32) {}

/// Remove a NUMA-node binding.
#[unsafe(no_mangle)]
pub extern "C" fn releaseThreadNode() {}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" fn fork_os_start(entry: *mut c_void) -> *mut c_void {
    unsafe {
        let mut cap = rts_lock();
        rts_evalStableIO(&raw mut cap, entry, core::ptr::null_mut());
        rts_unlock(cap);
        rts_done();
    }
    core::ptr::null_mut()
}

/// Start a bound Haskell action on a detached OS thread.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn forkOS_createThread(entry: *mut c_void) -> c_int {
    let mut thread = 0usize;
    let result =
        unsafe { pthread_create(&raw mut thread, core::ptr::null(), fork_os_start, entry) };
    if result == 0 {
        unsafe { pthread_detach(thread) };
    }
    result
}

/// Report that this RTS way cannot start bound OS threads.
#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub extern "C" fn forkOS_createThread(_entry: *mut c_void) -> c_int {
    -1
}

/// Set the calling thread's affinity to the CPUs assigned to one capability.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_set_thread_affinity(n: u32, m: u32) {
    if m == 0 {
        return;
    }
    let nproc = unsafe { getNumberOfProcessors() };
    let mut mask = [0u64; 16];
    let mut cpu = n;
    while cpu < nproc && cpu < 1024 {
        mask[(cpu / 64) as usize] |= 1u64 << (cpu % 64);
        let Some(next) = cpu.checked_add(m) else {
            break;
        };
        cpu = next;
    }
    unsafe { sched_setaffinity(0, size_of::<[u64; 16]>(), mask.as_ptr()) };
}

/// Read the native Linux thread ID for an eventlog record.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_kernel_thread_id(syscall_number: c_long) -> u64 {
    unsafe { syscall(syscall_number) as c_int as u64 }
}

const NANOSECONDS_PER_SECOND: i64 = 1_000_000_000;

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

const _: () = {
    assert!(size_of::<Timespec>() == 16);
    assert!(offset_of!(Timespec, tv_nsec) == 8);
};

// Note [Condition deadline arithmetic]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// C reads the condition clock. Rust adds the RTS duration and normalizes
// nanoseconds. The seconds addition uses the native x86-64 unsigned result.
core::arch::global_asm!(".hidden ghc_rust_condition_deadline");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_condition_deadline(ts: *mut Timespec, timeout: i64) {
    unsafe {
        let seconds = timeout / NANOSECONDS_PER_SECOND;
        let remainder = timeout % NANOSECONDS_PER_SECOND;
        let nanos = (*ts).tv_nsec.wrapping_add(remainder);
        let carry = nanos / NANOSECONDS_PER_SECOND;
        (*ts).tv_sec = ((*ts).tv_sec as u64)
            .wrapping_add(seconds as u64)
            .wrapping_add(carry as u64) as i64;
        (*ts).tv_nsec = nanos % NANOSECONDS_PER_SECOND;
    }
}
