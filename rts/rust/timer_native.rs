#![no_std]

use core::ffi::{c_char, c_int, c_short, c_uint, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicI64, AtomicUsize, Ordering};

include!(env!("TIMER_NATIVE_LAYOUT_RS"));

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanoseconds: i64,
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

#[repr(C, align(8))]
struct SigSet([u8; 128]);

const _: () = {
    assert!(PREEMPTION_ENABLED == 1);
    assert!(SIGSET_BYTES == size_of::<SigSet>() && SIGSET_ALIGNMENT == align_of::<SigSet>());
    assert!(PTHREAD_T_BYTES == size_of::<usize>());
    assert!(TIMESPEC_BYTES == size_of::<Timespec>());
    assert!(TIMESPEC_NANOSECONDS == offset_of!(Timespec, nanoseconds));
    assert!(POLLFD_BYTES == size_of::<PollFd>());
    assert!(POLLFD_EVENTS == offset_of!(PollFd, events));
};

type TickProc = unsafe extern "C" fn(c_int);
type ThreadProc = unsafe extern "C" fn(*mut c_void) -> *mut c_void;

static INTERVAL: AtomicI64 = AtomicI64::new(0);
static TICK_PROC: AtomicUsize = AtomicUsize::new(0);
static THREAD_ID: AtomicUsize = AtomicUsize::new(0);
static NOTIFY_FD: AtomicI32 = AtomicI32::new(-1);
#[cfg(ghc_rts_threaded)]
static INTERRUPT_REQUEST: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

unsafe extern "C" {
    static RtsFlags: u8;
    #[cfg(not(ghc_rts_threaded))]
    static MainCapability: u8;
    fn ghc_rust_ticker_init_timeout(timeout: *mut Timespec, interval: i64);
    fn ghc_rust_ticker_init_pollfd(pollfd: *mut PollFd, fd: c_int, events: c_short);
    fn ghc_rust_ticker_init_requests();
    fn ghc_rust_ticker_load_requests() -> c_uint;
    fn ghc_rust_ticker_set_paused(paused: bool);
    fn ghc_rust_ticker_request_exit();
    fn ghc_rust_new_fd_wakeup(flags: c_int, fd_r: *mut c_int, fd_w: *mut c_int) -> c_int;
    fn ghc_rust_close_fd_wakeup(fd: c_int);
    fn ghc_rust_send_fd_wakeup(fd: c_int) -> isize;
    fn ghc_rust_collect_fd_wakeup(fd: c_int) -> isize;
    fn ghc_rust_context_switch_tick(interval: c_int) -> bool;
    fn ghc_rust_eventlog_flush_tick(interval: c_int, running: bool) -> bool;
    fn initProfTimer();
    fn handleProfTick();
    fn contextSwitchAllCapabilities();
    #[cfg(ghc_rts_threaded)]
    fn eventLogStatus() -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn flushEventLog(cap: *mut *mut u8);
    fn handleIdleGcTick();
    #[cfg(ghc_rts_threaded)]
    fn prodOneCapability();
    #[cfg(not(ghc_rts_threaded))]
    fn interruptIOManager(manager: *mut u8);
    fn ppoll(
        fds: *mut PollFd,
        count: usize,
        timeout: *const Timespec,
        mask: *const SigSet,
    ) -> c_int;
    fn pthread_create(
        id: *mut usize,
        attr: *const c_void,
        start: ThreadProc,
        arg: *mut c_void,
    ) -> c_int;
    fn pthread_join(id: usize, result: *mut *mut c_void) -> c_int;
    fn pthread_self() -> usize;
    fn pthread_setname_np(id: usize, name: *const c_char) -> c_int;
    fn pthread_sigmask(how: c_int, mask: *const SigSet, old_mask: *mut SigSet) -> c_int;
    fn sigfillset(mask: *mut SigSet) -> c_int;
    fn __errno_location() -> *mut c_int;
    fn sysErrorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
    fn stg_exit(status: c_int) -> !;
}

unsafe fn flag_i64(offset: usize) -> i64 {
    unsafe { ptr::read_unaligned((&raw const RtsFlags).cast::<u8>().add(offset).cast()) }
}

unsafe fn flag_i32(offset: usize) -> c_int {
    unsafe { ptr::read_unaligned((&raw const RtsFlags).cast::<u8>().add(offset).cast()) }
}

unsafe fn notify() {
    let fd = NOTIFY_FD.load(Ordering::Relaxed);
    let result = unsafe { ghc_rust_send_fd_wakeup(fd) };
    if result < 0 && unsafe { *__errno_location() } != EAGAIN_VALUE as c_int {
        unsafe {
            sysErrorBelch(c"sendFdWakeup write".as_ptr());
            stg_exit(1);
        }
    }
}

unsafe extern "C" fn ticker_thread(_: *mut c_void) -> *mut c_void {
    unsafe { pthread_setname_np(pthread_self(), c"ghc_ticker".as_ptr()) };
    let mut timeout = Timespec {
        seconds: 0,
        nanoseconds: 0,
    };
    let mut pollfd = PollFd {
        fd: -1,
        events: 0,
        revents: 0,
    };
    unsafe {
        ghc_rust_ticker_init_timeout(&raw mut timeout, INTERVAL.load(Ordering::Relaxed));
        ghc_rust_ticker_init_pollfd(
            &raw mut pollfd,
            NOTIFY_FD.load(Ordering::Relaxed),
            POLLIN_VALUE as c_short,
        );
    }
    let mut paused = true;
    let mut exit = false;
    while !exit {
        let duration = if paused {
            ptr::null()
        } else {
            &raw const timeout
        };
        let ready = unsafe { ppoll(&raw mut pollfd, 1, duration, ptr::null()) };
        if ready == 0 {
            let callback: TickProc =
                unsafe { core::mem::transmute(TICK_PROC.load(Ordering::Relaxed)) };
            unsafe { callback(0) };
        } else if ready > 0 {
            let result = unsafe { ghc_rust_collect_fd_wakeup(pollfd.fd) };
            if result < 0 && unsafe { *__errno_location() } != EAGAIN_VALUE as c_int {
                unsafe {
                    sysErrorBelch(c"collectFdWakeup read".as_ptr());
                    stg_exit(1);
                }
            }
            let requests = unsafe { ghc_rust_ticker_load_requests() };
            paused = requests & 1 != 0;
            exit = requests & 2 != 0;
            #[cfg(ghc_rts_threaded)]
            if INTERRUPT_REQUEST.swap(false, Ordering::Relaxed) {
                unsafe { wakeUpRts() };
            }
        } else if unsafe { *__errno_location() } != EINTR_VALUE as c_int {
            unsafe { sysErrorBelch(c"Ticker: poll failed".as_ptr()) };
        }
    }
    ptr::null_mut()
}

/// Create a paused ticker thread. Recreate its eventfd after fork.
///
/// # Safety
///
/// The caller must stop any live ticker before another initialization.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initTicker(interval: i64, tick: TickProc) {
    INTERVAL.store(interval, Ordering::Relaxed);
    TICK_PROC.store(tick as usize, Ordering::Relaxed);
    unsafe { ghc_rust_ticker_init_requests() };
    #[cfg(ghc_rts_threaded)]
    INTERRUPT_REQUEST.store(false, Ordering::Relaxed);
    let old_fd = NOTIFY_FD.swap(-1, Ordering::Relaxed);
    if old_fd >= 0 {
        unsafe { ghc_rust_close_fd_wakeup(old_fd) };
    }
    let mut fd_r = -1;
    let mut fd_w = -1;
    if unsafe { ghc_rust_new_fd_wakeup(EVENTFD_FLAGS as c_int, &raw mut fd_r, &raw mut fd_w) } < 0 {
        unsafe {
            sysErrorBelch(c"newFdWakeup eventfd()".as_ptr());
            stg_exit(1);
        }
    }
    if fd_r != fd_w {
        unsafe { barf(c"Ticker: eventfd returned two descriptors".as_ptr()) };
    }
    NOTIFY_FD.store(fd_r, Ordering::Release);
    let mut all_signals = SigSet([0; 128]);
    let mut old_signals = SigSet([0; 128]);
    unsafe { sigfillset(&raw mut all_signals) };
    let masked = unsafe {
        pthread_sigmask(
            SIG_SETMASK_VALUE as c_int,
            &raw const all_signals,
            &raw mut old_signals,
        )
    };
    let mut thread = 0;
    let result =
        unsafe { pthread_create(&raw mut thread, ptr::null(), ticker_thread, ptr::null_mut()) };
    if masked == 0 {
        unsafe {
            pthread_sigmask(
                SIG_SETMASK_VALUE as c_int,
                &raw const old_signals,
                ptr::null_mut(),
            );
        }
    }
    if result != 0 {
        unsafe { barf(c"Ticker: Failed to spawn thread: %d".as_ptr(), result) };
    }
    THREAD_ID.store(thread, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pauseTicker() {
    unsafe { ghc_rust_ticker_set_paused(true) };
    unsafe { notify() };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn unpauseTicker() {
    unsafe { ghc_rust_ticker_set_paused(false) };
    unsafe { notify() };
}

#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn wakeUpRtsViaTicker() {
    INTERRUPT_REQUEST.store(true, Ordering::Relaxed);
    unsafe { notify() };
}

/// Stop the ticker thread before releasing its eventfd.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitTicker() {
    unsafe { ghc_rust_ticker_request_exit() };
    unsafe { notify() };
    let result = unsafe { pthread_join(THREAD_ID.load(Ordering::Relaxed), ptr::null_mut()) };
    if result != 0 {
        unsafe { barf(c"Ticker: Failed to join: %d".as_ptr(), result) };
    }
    let fd = NOTIFY_FD.swap(-1, Ordering::Relaxed);
    unsafe { ghc_rust_close_fd_wakeup(fd) };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn wakeUpRts() {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        prodOneCapability();
    }
    #[cfg(not(ghc_rts_threaded))]
    unsafe {
        let manager = ptr::read_unaligned(
            (&raw const MainCapability)
                .cast::<u8>()
                .add(CAP_IOMGR)
                .cast(),
        );
        interruptIOManager(manager);
    }
}

unsafe extern "C" fn handle_tick(_: c_int) {
    unsafe { handleProfTick() };
    let context_ticks = unsafe { flag_i32(FLAGS_CONTEXT_TICKS) };
    if unsafe { ghc_rust_context_switch_tick(context_ticks) } {
        unsafe { contextSwitchAllCapabilities() };
    }
    #[cfg(ghc_rts_threaded)]
    {
        let eventlog_ticks = unsafe { flag_i32(FLAGS_EVENTLOG_FLUSH_TICKS) };
        let running = unsafe { eventLogStatus() } == EVENTLOG_RUNNING_VALUE as c_int;
        if unsafe { ghc_rust_eventlog_flush_tick(eventlog_ticks, running) } {
            unsafe { flushEventLog(ptr::null_mut()) };
        }
    }
    if THREADED_IDLEGC_ENABLED != 0 {
        unsafe { handleIdleGcTick() };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn initTimer() {
    unsafe { initProfTimer() };
    let interval = unsafe { flag_i64(FLAGS_TICK_INTERVAL) };
    if interval != 0 {
        unsafe { initTicker(interval, handle_tick) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn stopTimer() {}

#[unsafe(no_mangle)]
pub extern "C" fn startTimer() {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pauseTimer() {
    if unsafe { flag_i64(FLAGS_TICK_INTERVAL) } != 0 {
        unsafe { pauseTicker() };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn unpauseTimer() {
    if unsafe { flag_i64(FLAGS_TICK_INTERVAL) } != 0 {
        unsafe { unpauseTicker() };
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitTimer() {
    if unsafe { flag_i64(FLAGS_TICK_INTERVAL) } != 0 {
        unsafe { exitTicker() };
    }
}
