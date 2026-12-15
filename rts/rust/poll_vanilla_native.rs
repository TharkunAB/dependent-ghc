#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_short, c_void};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

include!(env!("POLL_VANILLA_LAYOUT_RS"));

const _: () = assert!(size_of::<PollFd>() == 8);

#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

#[derive(Clone, Copy)]
struct Request {
    tso: *mut u8,
    fd: c_int,
    deadline: i64,
    kind: u8,
}

const KIND_READ: u8 = 0;
const KIND_WRITE: u8 = 1;
const KIND_DELAY: u8 = 2;

static mut REQUESTS: *mut Request = ptr::null_mut();
static mut REQUEST_COUNT: usize = 0;
static mut REQUEST_CAPACITY: usize = 0;
static mut REQUEST_MANAGER: *mut u8 = ptr::null_mut();

unsafe extern "C" {
    static iomgr_type: c_int;
    static sched_state: AtomicUsize;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgReallocBytes(address: *mut c_void, bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(address: *mut c_void);
    fn getMonotonicTime() -> i64;
    fn poll(fds: *mut PollFd, count: usize, timeout_ms: c_int) -> c_int;
    fn __errno_location() -> *mut c_int;
    fn ghc_rust_send_fd_wakeup(fd: c_int) -> isize;
    fn ghc_rust_collect_fd_wakeup(fd: c_int) -> isize;
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn startPendingSignalHandlers(cap: *mut u8);
    fn notifyIdleGcDeadlock() -> bool;
    fn sysErrorBelch(format: *const c_char, ...);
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
unsafe fn capability(manager: *mut u8) -> *mut u8 {
    unsafe { read(manager, IOMGR_CAP) }
}

#[inline]
unsafe fn run_queue_empty(manager: *mut u8) -> bool {
    unsafe { read::<u32>(capability(manager), CAP_N_RUN_QUEUE) == 0 }
}

#[inline]
unsafe fn set_reason(tso: *mut u8, value: u32) {
    unsafe { AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).store(value, Ordering::Release) }
}

// Note [Vanilla poll requests]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The vanilla RTS has one capability. Store blocked TSOs in host memory and
// visit those pointers in markCapabilityIOManager. Use nonclosure block tags
// so the moving collector does not treat the TSO's file descriptor as a heap
// pointer. A request leaves the list before its TSO enters the run queue.

unsafe fn reserve(manager: *mut u8) {
    unsafe {
        if iomgr_type != IO_MANAGER_POLL_VALUE as c_int {
            barf(c"native poll: unexpected I/O manager".as_ptr());
        }
        if REQUEST_MANAGER.is_null() {
            REQUEST_MANAGER = manager;
        } else if REQUEST_MANAGER != manager {
            barf(c"native poll: multiple vanilla capabilities".as_ptr());
        }
        if REQUEST_COUNT == c_int::MAX as usize {
            barf(c"native poll: too many requests".as_ptr());
        }
        if REQUEST_COUNT == REQUEST_CAPACITY {
            let capacity = if REQUEST_CAPACITY == 0 {
                16
            } else {
                REQUEST_CAPACITY
                    .checked_mul(2)
                    .unwrap_or_else(|| barf(c"native poll: request count overflow".as_ptr()))
            };
            let bytes = capacity
                .checked_mul(size_of::<Request>())
                .unwrap_or_else(|| barf(c"native poll: request size overflow".as_ptr()));
            REQUESTS = if REQUESTS.is_null() {
                stgMallocBytes(bytes, c"vanilla poll requests".as_ptr()).cast()
            } else {
                stgReallocBytes(REQUESTS.cast(), bytes, c"vanilla poll requests".as_ptr()).cast()
            };
            REQUEST_CAPACITY = capacity;
        }
    }
}

unsafe fn add_request(manager: *mut u8, request: Request) {
    unsafe {
        reserve(manager);
        REQUESTS.add(REQUEST_COUNT).write(request);
        REQUEST_COUNT += 1;
    }
}

unsafe fn remove_request(index: usize) -> Request {
    unsafe {
        let last = REQUEST_COUNT - 1;
        let request = REQUESTS.add(index).read();
        if index != last {
            REQUESTS.add(index).write(REQUESTS.add(last).read());
        }
        REQUEST_COUNT = last;
        request
    }
}

unsafe fn complete(manager: *mut u8, index: usize, outcome: usize, error: c_int) {
    unsafe {
        let request = remove_request(index);
        if request.kind != KIND_DELAY {
            let stack: *mut u8 = read(request.tso, TSO_STACK);
            let sp: *mut usize = read(stack, STACK_SP);
            sp.add(1).write(outcome);
            sp.add(2).write(error as usize);
        }
        appendToRunQueue(capability(manager).cast(), request.tso.cast());
        set_reason(request.tso, NOT_BLOCKED_VALUE as u32);
    }
}

/// Complete one descriptor request at its current dense index.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_poll_complete_slot(
    manager: *mut c_void,
    index: c_int,
    revents: c_short,
) {
    unsafe {
        if index < 0 || index as usize >= REQUEST_COUNT || revents == 0 {
            barf(c"native poll: invalid completion index".as_ptr());
        }
        let error = if revents & (POLLNVAL_VALUE as c_short) != 0 {
            EBADF_VALUE as c_int
        } else {
            0
        };
        complete(
            manager.cast(),
            index as usize,
            if error == 0 { 0 } else { IO_RESULT_FAILED },
            error,
        );
    }
}

unsafe fn wait_timeout(wait: bool, now: i64) -> c_int {
    if !wait {
        return 0;
    }
    let mut next = i64::MAX;
    unsafe {
        for index in 0..REQUEST_COUNT {
            let request = REQUESTS.add(index).read();
            if request.kind == KIND_DELAY {
                next = next.min(request.deadline);
            }
        }
    }
    if next == i64::MAX {
        -1
    } else {
        let ns = next.saturating_sub(now).max(0);
        ns.saturating_add(999_999)
            .saturating_div(1_000_000)
            .min((c_int::MAX / 1000) as i64) as c_int
    }
}

unsafe fn poll_requests(manager: *mut u8, wait: bool) -> bool {
    unsafe {
        let count = REQUEST_COUNT;
        let bytes = (count + 1)
            .checked_mul(size_of::<PollFd>())
            .unwrap_or_else(|| barf(c"native poll: descriptor size overflow".as_ptr()));
        let fds = stgMallocBytes(bytes, c"vanilla poll descriptors".as_ptr()).cast::<PollFd>();
        let wake_fd: c_int = read(manager, IOMGR_INTERRUPT_FD_R);
        fds.write(PollFd {
            fd: wake_fd,
            events: POLLIN_VALUE as c_short,
            revents: 0,
        });
        for index in 0..count {
            let request = REQUESTS.add(index).read();
            let events = match request.kind {
                KIND_READ => POLLIN_VALUE as c_short,
                KIND_WRITE => POLLOUT_VALUE as c_short,
                _ => 0,
            };
            fds.add(index + 1).write(PollFd {
                fd: if request.kind == KIND_DELAY {
                    -1
                } else {
                    request.fd
                },
                events,
                revents: 0,
            });
        }
        let timeout = wait_timeout(wait, getMonotonicTime());
        let result = poll(fds, count + 1, timeout);
        if result < 0 {
            let error = *__errno_location();
            stgFree(fds.cast());
            if error == EINTR_VALUE as c_int {
                return true;
            }
            sysErrorBelch(c"native poll: poll".as_ptr());
            barf(c"native poll: poll failed".as_ptr());
        }
        let interrupted = fds.read().revents != 0;
        if interrupted {
            ghc_rust_collect_fd_wakeup(wake_fd);
        }
        let now = getMonotonicTime();
        for index in (0..count).rev() {
            let request = REQUESTS.add(index).read();
            if request.kind == KIND_DELAY {
                if now >= request.deadline {
                    complete(manager, index, 0, 0);
                }
            } else {
                let ready = fds.add(index + 1).read().revents;
                if ready != 0 {
                    ghc_rust_poll_complete_slot(manager.cast(), index as c_int, ready);
                }
            }
        }
        stgFree(fds.cast());
        !interrupted
    }
}

/// Start the in-RTS poll manager. It needs no Haskell worker.
#[unsafe(no_mangle)]
pub extern "C" fn startIOManager() {}

/// Stop the in-RTS poll manager. The scheduler has no I/O worker to stop.
#[unsafe(no_mangle)]
pub extern "C" fn stopIOManager() {}

/// Release host memory after the scheduler stops.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitIOManager(_wait_threads: bool) {
    unsafe {
        if !REQUESTS.is_null() {
            stgFree(REQUESTS.cast());
        }
        REQUESTS = ptr::null_mut();
        REQUEST_COUNT = 0;
        REQUEST_CAPACITY = 0;
        REQUEST_MANAGER = ptr::null_mut();
    }
}

/// The vanilla RTS does not use a Haskell I/O manager control descriptor.
#[unsafe(no_mangle)]
pub extern "C" fn setIOManagerControlFd(_capability: u32, _fd: c_int) {}

/// The vanilla RTS keeps its I/O manager through fork.
#[unsafe(no_mangle)]
pub extern "C" fn restartIOManager(_manager: *mut u8, _cap: *mut *mut u8) {}

/// The vanilla RTS has one capability.
#[unsafe(no_mangle)]
pub extern "C" fn notifyIOManagerCapabilitiesChanged(_manager: *mut u8, _cap: *mut *mut u8) {}

/// Update the blocked TSO roots held by the host request list.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCapabilityIOManager(
    visitor: unsafe extern "C" fn(*mut c_void, *mut *mut u8),
    user: *mut c_void,
    manager: *mut u8,
) {
    unsafe {
        if REQUEST_MANAGER != manager {
            return;
        }
        for index in 0..REQUEST_COUNT {
            visitor(user, &raw mut (*REQUESTS.add(index)).tso);
        }
    }
}

/// Wake the poll call when the capability receives an interrupt.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interruptIOManager(manager: *mut u8) {
    let fd: c_int = unsafe { read(manager, IOMGR_INTERRUPT_FD_W) };
    unsafe { ghc_rust_send_fd_wakeup(fd) };
}

/// Check ready descriptors and expired delays without waiting.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pollCompletedTimeoutsOrIO(manager: *mut u8) {
    unsafe { poll_requests(manager, false) };
    unsafe { startPendingSignalHandlers(capability(manager)) };
}

/// Wait for a descriptor, delay, or capability interrupt.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn awaitCompletedTimeoutsOrIO(manager: *mut u8) -> bool {
    unsafe {
        loop {
            startPendingSignalHandlers(capability(manager));
            if !run_queue_empty(manager)
                || sched_state.load(Ordering::Acquire) != SCHED_RUNNING_VALUE
            {
                return true;
            }
            if REQUEST_COUNT == 0 && notifyIdleGcDeadlock() {
                return false;
            }
            if !poll_requests(manager, true) {
                return false;
            }
            startPendingSignalHandlers(capability(manager));
            if !run_queue_empty(manager)
                || sched_state.load(Ordering::Acquire) != SCHED_RUNNING_VALUE
            {
                return true;
            }
        }
    }
}

/// Register one descriptor readiness request for a blocked TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncIOWaitReady(
    manager: *mut u8,
    tso: *mut u8,
    operation: c_int,
    fd: isize,
) -> c_int {
    if fd < 0 || fd > c_int::MAX as isize {
        return -(EBADF_VALUE as c_int);
    }
    let kind = if operation == IO_READ_VALUE as c_int {
        KIND_READ
    } else if operation == IO_WRITE_VALUE as c_int {
        KIND_WRITE
    } else {
        unsafe { barf(c"native poll: invalid I/O operation".as_ptr()) }
    };
    unsafe {
        add_request(
            manager,
            Request {
                tso,
                fd: fd as c_int,
                deadline: 0,
                kind,
            },
        );
        write(tso, TSO_BLOCK_FD, fd);
        set_reason(
            tso,
            (if kind == KIND_READ {
                BLOCKED_ON_READ_VALUE
            } else {
                BLOCKED_ON_WRITE_VALUE
            } | BLOCK_INFO_NONCLOSURE) as u32,
        );
    }
    IO_RESULT_ASYNC as c_int
}

/// Cancel one descriptor request and put its TSO on the run queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncIOCancel(manager: *mut u8, tso: *mut u8) {
    unsafe {
        for index in 0..REQUEST_COUNT {
            if REQUESTS.add(index).read().tso == tso {
                complete(manager, index, IO_RESULT_CANCELLED, 0);
                return;
            }
        }
    }
}

/// Register a monotonic delay for a blocked TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncDelay(manager: *mut u8, tso: *mut u8, delay_us: isize) -> bool {
    unsafe {
        let deadline = getMonotonicTime().saturating_add((delay_us as i64).saturating_mul(1000));
        add_request(
            manager,
            Request {
                tso,
                fd: -1,
                deadline,
                kind: KIND_DELAY,
            },
        );
        write(tso, TSO_BLOCK_FD, 0isize);
        set_reason(tso, (BLOCKED_ON_DELAY_VALUE | BLOCK_INFO_NONCLOSURE) as u32);
    }
    true
}

/// Cancel one delay and put its TSO on the run queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncDelayCancel(manager: *mut u8, tso: *mut u8) {
    unsafe { syncIOCancel(manager, tso) };
}
