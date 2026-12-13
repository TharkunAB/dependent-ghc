#![no_std]

use core::ffi::{c_char, c_int, c_void};
#[cfg(ghc_rts_threaded)]
use core::ptr::copy_nonoverlapping;
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};

const SIGSET_WORDS: usize = 16;
const SIGSET_SIZE: usize = SIGSET_WORDS * core::mem::size_of::<usize>();
#[cfg(ghc_rts_threaded)]
const SIGINFO_SIZE: usize = 128;
const SIG_BLOCK: c_int = 0;
const SIG_UNBLOCK: c_int = 1;
const SIG_SETMASK: c_int = 2;
const SIGALRM: c_int = 14;
const SIGINT: c_int = 2;
const SIGQUIT: c_int = 3;
const SIGPIPE: c_int = 13;
const SIGSTOP: c_int = 19;
const SIGTSTP: c_int = 20;
#[cfg(ghc_rts_threaded)]
const SIGCHLD: c_int = 17;
#[cfg(ghc_rts_threaded)]
const SIG_IGN: usize = 1;
#[cfg(ghc_rts_threaded)]
const SA_NOCLDSTOP: c_int = 1;
#[cfg(ghc_rts_threaded)]
const SA_SIGINFO: c_int = 4;
#[cfg(ghc_rts_threaded)]
const SA_RESETHAND: c_int = 0x8000_0000u32 as c_int;
const STG_SIG_DFL: c_int = -1;
#[cfg(ghc_rts_threaded)]
const STG_SIG_IGN: c_int = -2;
#[cfg(ghc_rts_threaded)]
const STG_SIG_ERR: c_int = -3;
#[cfg(ghc_rts_threaded)]
const STG_SIG_HAN: c_int = -4;
#[cfg(ghc_rts_threaded)]
const STG_SIG_RST: c_int = -5;
#[cfg(ghc_rts_threaded)]
const EAGAIN: c_int = 11;

#[repr(C)]
struct SigAction {
    handler: usize,
    mask: [usize; SIGSET_WORDS],
    flags: c_int,
    restorer: *mut c_void,
}

const _: () = assert!(core::mem::size_of::<SigAction>() == 152);
const _: () = assert!(core::mem::offset_of!(SigAction, mask) == 8);
const _: () = assert!(SIGSET_SIZE == 128);

unsafe extern "C" {
    fn sigemptyset(set: *mut c_void) -> c_int;
    fn sigaddset(set: *mut c_void, sig: c_int) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn sigdelset(set: *mut c_void, sig: c_int) -> c_int;
    fn sigprocmask(how: c_int, set: *const c_void, old: *mut c_void) -> c_int;
    fn sigaction(sig: c_int, action: *const SigAction, old: *mut SigAction) -> c_int;
    fn hs_exit_(wait_foreign_calls: bool);
    fn getpid() -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn exit(status: c_int) -> !;
    fn _exit(status: c_int) -> !;
    fn write(fd: c_int, buffer: *const c_void, len: usize) -> isize;
    fn tcgetattr(fd: c_int, termios: *mut c_void) -> c_int;
    fn tcsetattr(fd: c_int, action: c_int, termios: *const c_void) -> c_int;
    fn __hscore_get_saved_termios(fd: c_int) -> *mut c_void;
    fn interruptAllCapabilities();
    #[cfg(ghc_rts_threaded)]
    fn wakeUpRtsViaTicker();
    #[cfg(ghc_rts_threaded)]
    static sched_state: AtomicUsize;
    fn sysErrorBelch(format: *const c_char, ...);
    #[cfg(ghc_rts_threaded)]
    fn __errno_location() -> *mut c_int;
    #[cfg(ghc_rts_threaded)]
    fn errorBelch(format: *const c_char, ...);
    #[cfg(ghc_rts_threaded)]
    fn barf(format: *const c_char, ...) -> !;
}

static LOCK: AtomicBool = AtomicBool::new(false);
static HANDLERS: [AtomicI32; 128] = [const { AtomicI32::new(STG_SIG_DFL) }; 128];
static TIMER_CONTROL_FD: AtomicI32 = AtomicI32::new(-1);
static mut USER_SIGNALS: [usize; SIGSET_WORDS] = [0; SIGSET_WORDS];
static mut SAVED_SIGNALS: [usize; SIGSET_WORDS] = [0; SIGSET_WORDS];

#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub static sched_state: AtomicUsize = AtomicUsize::new(0);

#[repr(C, align(8))]
struct TermiosBuf([u8; 64]);

unsafe extern "C" fn shutdown_handler(_sig: c_int) {
    if unsafe { sched_state.load(Ordering::SeqCst) } >= 1 {
        unsafe { _exit(252) }; // EXIT_INTERRUPTED
    }
    unsafe { interruptStgRts() };
}

unsafe extern "C" fn empty_handler(_sig: c_int) {}

unsafe extern "C" fn backtrace_handler(_sig: c_int) {
    const MESSAGE: &[u8] = b"This build does not support backtraces.\n";
    unsafe { write(2, MESSAGE.as_ptr().cast(), MESSAGE.len()) };
}

unsafe extern "C" fn sigtstp_handler(_sig: c_int) {
    let mut termios = [
        TermiosBuf([0; 64]),
        TermiosBuf([0; 64]),
        TermiosBuf([0; 64]),
    ];
    for fd in 0..3 {
        if !unsafe { __hscore_get_saved_termios(fd) }.is_null() {
            unsafe { tcgetattr(fd, termios[fd as usize].0.as_mut_ptr().cast()) };
        }
    }
    unsafe { kill(getpid(), SIGSTOP) };
    for fd in 0..3 {
        if !unsafe { __hscore_get_saved_termios(fd) }.is_null() {
            unsafe { tcsetattr(fd, 0, termios[fd as usize].0.as_ptr().cast()) };
        }
    }
}

unsafe fn install_default_handler(sig: c_int, handler: usize, warning: *const c_char) {
    let mut action = SigAction {
        handler,
        mask: [0; SIGSET_WORDS],
        flags: 0,
        restorer: null_mut(),
    };
    unsafe { sigemptyset(action.mask.as_mut_ptr().cast()) };
    if unsafe { sigaction(sig, &action, null_mut()) } != 0 {
        unsafe { sysErrorBelch(warning) };
    }
}

unsafe fn set_sigtstp_action(handle: bool) {
    let handler = if handle { sigtstp_handler as usize } else { 0 };
    unsafe {
        install_default_handler(
            SIGTSTP,
            handler,
            c"warning: failed to install SIGTSTP handler".as_ptr(),
        )
    };
}

/// Interrupt execution after a SIGINT request.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interruptStgRts() {
    unsafe {
        sched_state.store(1, Ordering::SeqCst);
        interruptAllCapabilities();
        #[cfg(ghc_rts_threaded)]
        wakeUpRtsViaTicker();
    }
}

/// Install the default Linux RTS signal actions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initDefaultHandlers() {
    unsafe {
        install_default_handler(
            SIGINT,
            shutdown_handler as usize,
            c"warning: failed to install SIGINT handler".as_ptr(),
        );
        install_default_handler(
            SIGPIPE,
            empty_handler as usize,
            c"warning: failed to install SIGPIPE handler".as_ptr(),
        );
        install_default_handler(
            SIGQUIT,
            backtrace_handler as usize,
            c"warning: failed to install SIGQUIT handler".as_ptr(),
        );
        set_sigtstp_action(true);
    }
}

/// Restore the default SIGINT, SIGPIPE and SIGTSTP actions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resetDefaultHandlers() {
    unsafe {
        install_default_handler(
            SIGINT,
            0,
            c"warning: failed to uninstall SIGINT handler".as_ptr(),
        );
        install_default_handler(
            SIGPIPE,
            0,
            c"warning: failed to uninstall SIGPIPE handler".as_ptr(),
        );
        set_sigtstp_action(false);
    }
}

#[unsafe(no_mangle)]
pub static mut nocldstop: isize = 0;

struct SignalLock;

impl SignalLock {
    fn acquire() -> Self {
        while LOCK
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }
        Self
    }
}

impl Drop for SignalLock {
    fn drop(&mut self) {
        LOCK.store(false, Ordering::Release);
    }
}

/// Prepare the set of signals installed by the Haskell program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initUserSignals() {
    unsafe { sigemptyset((&raw mut USER_SIGNALS).cast()) };
}

/// Discard the saved handler actions during RTS shutdown.
#[unsafe(no_mangle)]
pub extern "C" fn freeSignalHandlers() {
    let _guard = SignalLock::acquire();
    for action in &HANDLERS {
        action.store(STG_SIG_DFL, Ordering::Relaxed);
    }
}

/// Complete user signal shutdown.
#[unsafe(no_mangle)]
pub extern "C" fn finiUserSignals() {}

/// Stop the RTS and terminate the process with a POSIX signal.
///
/// # Safety
///
/// The caller must not need the RTS after this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn shutdownHaskellAndSignal(sig: c_int, fast_exit: c_int) -> ! {
    unsafe {
        if fast_exit == 0 {
            hs_exit_(false);
        }
        let mut action = SigAction {
            handler: 0,
            mask: [0; SIGSET_WORDS],
            flags: 0,
            restorer: null_mut(),
        };
        sigemptyset(action.mask.as_mut_ptr().cast());
        sigaction(sig, &action, null_mut());

        let mut set = [0usize; SIGSET_WORDS];
        sigemptyset(set.as_mut_ptr().cast());
        sigaddset(set.as_mut_ptr().cast(), sig);
        sigprocmask(SIG_UNBLOCK, set.as_ptr().cast(), null_mut());

        // Linux assigns 18 through 22 to the stop and continue signals.
        if !(18..=22).contains(&sig) {
            kill(getpid(), sig);
        }
        exit(255)
    }
}

/// Block signals for which the Haskell program installed a handler.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn blockUserSignals() {
    unsafe {
        sigprocmask(
            SIG_BLOCK,
            (&raw const USER_SIGNALS).cast(),
            (&raw mut SAVED_SIGNALS).cast(),
        )
    };
}

/// Restore the signal mask saved by `blockUserSignals`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unblockUserSignals() {
    unsafe { sigprocmask(SIG_SETMASK, (&raw const SAVED_SIGNALS).cast(), null_mut()) };
}

#[cfg(ghc_rts_threaded)]
unsafe extern "C" fn signal_handler(sig: c_int, info: *const c_void, _context: *mut c_void) {
    unsafe { timerManagerNotifySignal(sig, info) };
}

/// Install one Haskell signal action and return its previous action.
///
/// # Safety
///
/// `mask`, when non-null, must point to a native `sigset_t`. The caller must
/// use this entry only in a threaded RTS build.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stg_sig_install(sig: c_int, spi: c_int, mask: *const c_void) -> c_int {
    let _guard = SignalLock::acquire();
    let mut signals = [0usize; SIGSET_WORDS];
    let mut old = [0usize; SIGSET_WORDS];
    if sig < 0
        || sig as usize >= HANDLERS.len()
        || unsafe { sigemptyset(signals.as_mut_ptr().cast()) } != 0
        || unsafe { sigaddset(signals.as_mut_ptr().cast(), sig) } != 0
        || unsafe { sigprocmask(SIG_BLOCK, signals.as_ptr().cast(), old.as_mut_ptr().cast()) } != 0
    {
        return STG_SIG_ERR;
    }

    let previous = HANDLERS[sig as usize].load(Ordering::Relaxed);
    let mut action = SigAction {
        handler: 0,
        mask: [0; SIGSET_WORDS],
        flags: 0,
        restorer: null_mut(),
    };
    match spi {
        STG_SIG_DFL => {}
        STG_SIG_IGN => action.handler = SIG_IGN,
        STG_SIG_HAN | STG_SIG_RST => {
            action.handler = signal_handler as *const () as usize;
            action.flags |= SA_SIGINFO;
            if spi == STG_SIG_RST {
                action.flags |= SA_RESETHAND;
            }
        }
        _ => unsafe { barf(c"stg_sig_install: bad spi".as_ptr()) },
    }
    if mask.is_null() {
        unsafe { sigemptyset(action.mask.as_mut_ptr().cast()) };
    } else {
        unsafe {
            copy_nonoverlapping(
                mask.cast::<u8>(),
                action.mask.as_mut_ptr().cast(),
                SIGSET_SIZE,
            )
        };
    }
    if sig == SIGCHLD && unsafe { nocldstop } != 0 {
        action.flags |= SA_NOCLDSTOP;
    }
    if unsafe { sigaction(sig, &action, null_mut()) } != 0 {
        unsafe { errorBelch(c"sigaction".as_ptr()) };
        return STG_SIG_ERR;
    }
    HANDLERS[sig as usize].store(spi, Ordering::Relaxed);
    if matches!(spi, STG_SIG_HAN | STG_SIG_RST) {
        unsafe { sigaddset((&raw mut USER_SIGNALS).cast(), sig) };
    } else {
        unsafe { sigdelset((&raw mut USER_SIGNALS).cast(), sig) };
    }
    if unsafe { sigprocmask(SIG_SETMASK, old.as_ptr().cast(), null_mut()) } != 0 {
        unsafe { errorBelch(c"sigprocmask".as_ptr()) };
        return STG_SIG_ERR;
    }
    previous
}

/// Return the legacy RTS timer signal number.
#[unsafe(no_mangle)]
pub extern "C" fn rtsTimerSignal() -> c_int {
    SIGALRM
}

/// Set the write end of the timer manager's signal pipe.
#[unsafe(no_mangle)]
pub extern "C" fn setTimerManagerControlFd(fd: c_int) {
    TIMER_CONTROL_FD.store(fd, Ordering::Relaxed);
}

/// Read the timer manager's current control descriptor.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_timer_control_fd() -> c_int {
    TIMER_CONTROL_FD.load(Ordering::SeqCst)
}

/// Clear and return the timer manager's control descriptor at shutdown.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_take_timer_control_fd() -> c_int {
    TIMER_CONTROL_FD.swap(-1, Ordering::Relaxed)
}

#[cfg(ghc_rts_threaded)]
core::arch::global_asm!(
    ".hidden ghc_rust_timer_control_fd",
    ".hidden ghc_rust_take_timer_control_fd"
);

/// Send one signal packet to the timer manager.
///
/// # Safety
///
/// `info`, when non-null, must point to a native `siginfo_t`.
#[unsafe(no_mangle)]
#[cfg(ghc_rts_threaded)]
pub unsafe extern "C" fn timerManagerNotifySignal(sig: c_int, info: *const c_void) {
    let fd = TIMER_CONTROL_FD.load(Ordering::Relaxed);
    if fd < 0 {
        return;
    }
    let mut packet = [0u8; SIGINFO_SIZE + 1];
    packet[0] = sig as u8;
    if !info.is_null() {
        unsafe { copy_nonoverlapping(info.cast::<u8>(), packet.as_mut_ptr().add(1), SIGINFO_SIZE) };
    }
    let result = unsafe { write(fd, packet.as_ptr().cast(), packet.len()) };
    if result == -1 && unsafe { *__errno_location() } == EAGAIN {
        unsafe { errorBelch(c"lost signal due to full pipe: %d\n".as_ptr(), sig) };
    }
}
