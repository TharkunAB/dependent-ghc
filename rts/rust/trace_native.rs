#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

include!(env!("TRACE_NATIVE_LAYOUT_RS"));

#[repr(C, align(8))]
struct Mutex([u8; 40]);

const _: () = {
    assert!(TRACING_ENABLED == 1);
    assert!(TRACE_CACHE_BYTES == 8);
    assert!(MUTEX_BYTES == core::mem::size_of::<Mutex>());
    assert!(MUTEX_ALIGNMENT == core::mem::align_of::<Mutex>());
};

type InitEvent = unsafe extern "C" fn();

#[repr(C)]
struct InitEventNode {
    callback: InitEvent,
    next: *mut InitEventNode,
}

#[unsafe(no_mangle)]
pub static RuntimeTraceFlagCache: [AtomicU8; 8] = [const { AtomicU8::new(0) }; 8];

#[unsafe(no_mangle)]
pub static eventlog_enabled: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
static mut state_change_mutex: Mutex = Mutex([0; 40]);

#[unsafe(no_mangle)]
static mut eventBufMutex: Mutex = Mutex([0; 40]);

static mut INIT_EVENTS: *mut InitEventNode = ptr::null_mut();

unsafe extern "C" {
    static RtsFlags: u8;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn errorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
    fn pthread_mutex_init(mutex: *mut Mutex, attr: *const c_void) -> c_int;
    fn pthread_mutex_destroy(mutex: *mut Mutex) -> c_int;
    fn pthread_mutex_lock(mutex: *mut Mutex) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut Mutex) -> c_int;
}

unsafe fn flag_bool(offset: usize) -> bool {
    unsafe { ptr::read((&raw const RtsFlags).cast::<u8>().add(offset)) != 0 }
}

unsafe fn trace_mode() -> c_int {
    unsafe {
        ptr::read_unaligned(
            (&raw const RtsFlags)
                .cast::<u8>()
                .add(FLAGS_TRACE_MODE)
                .cast(),
        )
    }
}

unsafe fn lock() {
    if unsafe { pthread_mutex_lock(&raw mut state_change_mutex) } != 0 {
        unsafe { barf(c"trace state mutex lock failed".as_ptr()) };
    }
}

unsafe fn unlock() {
    if unsafe { pthread_mutex_unlock(&raw mut state_change_mutex) } != 0 {
        unsafe { barf(c"trace state mutex unlock failed".as_ptr()) };
    }
}

/// Initialize the disabled trace state used by the native compiler path.
///
/// Trace options need the binary eventlog provider. Reject them before any
/// event producer can observe an enabled flag.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initTracing() {
    unsafe {
        if trace_mode() != TRACE_NONE_VALUE as c_int
            || [
                FLAGS_TRACE_SCHEDULER,
                FLAGS_TRACE_GC,
                FLAGS_TRACE_NONMOVING,
                FLAGS_TRACE_SPARK_SAMPLED,
                FLAGS_TRACE_SPARK_FULL,
                FLAGS_TRACE_USER,
                FLAGS_TRACE_IPE,
                FLAGS_DEBUG_SCHEDULER,
                FLAGS_DEBUG_GC,
                FLAGS_DEBUG_SPARKS,
                FLAGS_DEBUG_IPE,
            ]
            .into_iter()
            .any(|offset| flag_bool(offset))
        {
            barf(c"Rust RTS event logging and trace options are not implemented".as_ptr());
        }
        if pthread_mutex_init(&raw mut state_change_mutex, ptr::null()) != 0
            || pthread_mutex_init(&raw mut eventBufMutex, ptr::null()) != 0
        {
            barf(c"trace state mutex initialization failed".as_ptr());
        }
        eventlog_enabled.store(false, Ordering::Relaxed);
        for flag in &RuntimeTraceFlagCache {
            flag.store(0, Ordering::Relaxed);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn eventLogStatus() -> c_int {
    EVENTLOG_NOT_SUPPORTED_VALUE as c_int
}

/// Reject dynamic eventlog activation until the binary writer is available.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn startEventLogging(_writer: *const c_void) -> bool {
    unsafe { errorBelch(c"Rust RTS event logging is not implemented".as_ptr()) };
    false
}

#[unsafe(no_mangle)]
pub extern "C" fn endEventLogging() {}

#[unsafe(no_mangle)]
pub extern "C" fn flushEventLog(_cap: *mut *mut u8) {}

#[unsafe(no_mangle)]
pub extern "C" fn flushTrace() {}

/// Remember a startup event and run it once, as the C startup path does.
///
/// # Safety
///
/// `callback` must remain callable until tracing is freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn postInitEvent(callback: InitEvent) {
    unsafe {
        let node = stgMallocBytes(
            core::mem::size_of::<InitEventNode>(),
            c"eventlog_init_func".as_ptr(),
        )
        .cast::<InitEventNode>();
        lock();
        node.write(InitEventNode {
            callback,
            next: INIT_EVENTS,
        });
        INIT_EVENTS = node;
        unlock();
        callback();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn resetInitEvents() {
    unsafe {
        lock();
        let mut node = INIT_EVENTS;
        INIT_EVENTS = ptr::null_mut();
        unlock();
        while !node.is_null() {
            let next = (*node).next;
            stgFree(node.cast());
            node = next;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeEventLogging() {
    unsafe { resetInitEvents() };
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn endTracing() {
    endEventLogging();
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeTracing() {
    unsafe {
        freeEventLogging();
        if pthread_mutex_destroy(&raw mut eventBufMutex) != 0
            || pthread_mutex_destroy(&raw mut state_change_mutex) != 0
        {
            barf(c"trace state mutex destruction failed".as_ptr());
        }
    }
}

/// Reinitialize trace locks in a forked child.
///
/// The child keeps its copied startup callbacks. Its eventlog is disabled.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resetTracing() {
    unsafe {
        if eventlog_enabled.load(Ordering::Relaxed) {
            barf(c"Rust RTS cannot restart an active eventlog".as_ptr());
        }
        ptr::write(&raw mut state_change_mutex, Mutex([0; 40]));
        ptr::write(&raw mut eventBufMutex, Mutex([0; 40]));
        if pthread_mutex_init(&raw mut state_change_mutex, ptr::null()) != 0
            || pthread_mutex_init(&raw mut eventBufMutex, ptr::null()) != 0
        {
            barf(c"trace state mutex reinitialization failed".as_ptr());
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn traceWallClockTime_() {}

/// Emit no memory-return event while trace mode is disabled.
///
/// `initTracing` rejects trace modes in the current native Rust RTS.
#[unsafe(no_mangle)]
pub extern "C" fn ghc_rust_gc_trace_mem_return(
    _cap: *mut u8,
    _got: u32,
    _needed: u32,
    _returned: u32,
) {
}

#[unsafe(no_mangle)]
pub extern "C" fn traceOSProcessInfo_() {}

/// IPE tracing remains disabled while the binary eventlog is unavailable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dumpIPEToEventLog() {
    if getTraceFlag(TRACE_IPE_VALUE as c_int) {
        unsafe { barf(c"Rust RTS IPE event logging is not implemented".as_ptr()) };
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn tracingAddCapabilities(_from: u32, _to: u32) {}

#[unsafe(no_mangle)]
pub extern "C" fn finishCapEventLogging() {}

#[unsafe(no_mangle)]
pub extern "C" fn getTraceFlag(flag: c_int) -> bool {
    (0..8).contains(&flag) && RuntimeTraceFlagCache[flag as usize].load(Ordering::Relaxed) != 0
}

/// Reject trace activation while the binary eventlog is unavailable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setTraceFlag(flag: c_int, value: bool) {
    if value {
        unsafe { barf(c"Rust RTS trace flags are not implemented".as_ptr()) };
    }
    if (0..8).contains(&flag) {
        RuntimeTraceFlagCache[flag as usize].store(0, Ordering::Relaxed);
    }
}
