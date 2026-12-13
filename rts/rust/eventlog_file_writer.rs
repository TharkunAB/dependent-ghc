use core::{
    ffi::{c_char, c_int, c_void},
    ptr, slice,
    sync::atomic::{AtomicI32, AtomicPtr, Ordering::Relaxed},
};

unsafe extern "C" {
    static mut prog_name: *mut c_char;

    fn sysErrorBelch(message: *const c_char, ...);
    fn stg_exit(code: c_int) -> !;

    fn getpid() -> c_int;
    fn strlen(value: *const c_char) -> usize;
    fn strdup(value: *const c_char) -> *mut c_char;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);

    fn fopen(filename: *const c_char, mode: *const c_char) -> *mut c_void;
    fn flockfile(file: *mut c_void);
    fn funlockfile(file: *mut c_void);
    fn fwrite(data: *const u8, size: usize, count: usize, file: *mut c_void) -> usize;
    fn fflush(file: *mut c_void) -> c_int;
    fn fclose(file: *mut c_void) -> c_int;
}

// EventLog.c serializes init and stop with the writer callbacks. Rust owns the
// stream from open to close. libc serializes writes and flushes on the stream.
static EVENT_LOG_FILE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

// The flag parser owns this string until the writer has opened the file.
static EVENT_LOG_OUTPUT: AtomicPtr<c_char> = AtomicPtr::new(ptr::null_mut());

// The child inherits this state from its parent. Reopening a default file in
// the same process also adds a PID. Explicit paths leave this state alone.
static EVENT_LOG_PID: AtomicI32 = AtomicI32::new(-1);

#[repr(C)]
struct EventLogWriter {
    init: unsafe extern "C" fn(),
    write: unsafe extern "C" fn(*mut c_void, usize) -> bool,
    flush: unsafe extern "C" fn(),
    stop: unsafe extern "C" fn(),
}

#[unsafe(no_mangle)]
static FileEventLogWriter: EventLogWriter = EventLogWriter {
    init: init_file_writer,
    write: write_file_writer,
    flush: ghc_rust_eventlog_flush,
    stop: ghc_rust_eventlog_stop,
};

#[unsafe(no_mangle)]
static NullEventLogWriter: EventLogWriter = EventLogWriter {
    init: noop,
    write: write_noop,
    flush: noop,
    stop: noop,
};

/// Set the file name used by the file writer callback.
///
/// # Safety
/// The pointer must be null or refer to a C string that remains valid until
/// the writer has initialized. Call this before event logging starts.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_eventlog_set_output(output: *mut c_char) {
    EVENT_LOG_OUTPUT.store(output, Relaxed);
}

unsafe extern "C" fn init_file_writer() {
    let program = unsafe { prog_name };
    let program = if program.is_null() {
        c"".as_ptr()
    } else {
        program
    };
    unsafe { ghc_rust_eventlog_init(program, EVENT_LOG_OUTPUT.load(Relaxed)) };
}

unsafe extern "C" fn write_file_writer(data: *mut c_void, size: usize) -> bool {
    unsafe { ghc_rust_eventlog_write(data.cast(), size) }
}

unsafe extern "C" fn noop() {}

unsafe extern "C" fn write_noop(_data: *mut c_void, _size: usize) -> bool {
    true
}

unsafe fn output_filename(program: *const c_char, output: *const c_char) -> *mut c_char {
    if !output.is_null() {
        return unsafe { strdup(output) };
    }

    unsafe {
        let len = strlen(program);
        let label = c"initEventLogFileWriter".as_ptr();
        let name = stgMallocBytes(len + 1, label).cast::<u8>();
        ptr::copy_nonoverlapping(program.cast::<u8>(), name, len + 1);
        // Linux getpid returns a positive pid_t (at most seven digits).
        // Keep the stock allocation size, with space for any c_int result.
        let mut digits = [0; 21];
        let mut first = digits.len();
        let mut pid = getpid() as u64;
        if EVENT_LOG_PID.swap(pid as c_int, Relaxed) != -1 {
            // A u64 needs at most twenty decimal digits. Leave one byte for
            // the separator when writing backward into the stack buffer.
            for digit in digits[1..].iter_mut().rev() {
                *digit = b'0' + (pid % 10) as u8;
                first -= 1;
                pid /= 10;
                if pid == 0 {
                    break;
                }
            }
            first -= 1;
            digits.as_mut_ptr().add(first).write(b'.');
        }
        let suffix = slice::from_raw_parts(digits.as_ptr().add(first), digits.len() - first);
        let extension = b".eventlog\0";
        let filename =
            stgMallocBytes(len + 20.max(suffix.len() + extension.len()), label).cast::<u8>();
        ptr::copy_nonoverlapping(name, filename, len);
        let end = filename.add(len);
        ptr::copy_nonoverlapping(suffix.as_ptr(), end, suffix.len());
        ptr::copy_nonoverlapping(extension.as_ptr(), end.add(suffix.len()), extension.len());
        stgFree(name.cast());
        filename.cast()
    }
}

/// Open the file and initialize the writer mutex.
/// # Safety
/// No other writer callback may run during initialization. The program name,
/// or the non-null output override, must be a valid C string.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_eventlog_init(
    program: *const c_char,
    output: *const c_char,
) {
    let filename = unsafe { output_filename(program, output) };
    let file = unsafe { fopen(filename, c"wb+".as_ptr()) };
    if file.is_null() {
        unsafe {
            sysErrorBelch(c"initEventLogFileWriter: can't open %s".as_ptr(), filename);
            stg_exit(1);
        }
    }
    unsafe {
        stgFree(filename.cast());
    }
    EVENT_LOG_FILE.store(file, Relaxed);
}

/// Write all bytes, or return false when a write reports no progress.
///
/// # Safety
///
/// The writer must be initialized. The buffer must be readable for
/// `remaining` bytes for the duration of the call.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_eventlog_write(
    mut data: *const u8,
    mut remaining: usize,
) -> bool {
    let file = EVENT_LOG_FILE.load(Relaxed);
    unsafe { flockfile(file) };
    while remaining > 0 {
        let written = unsafe { fwrite(data, 1, remaining, file) };
        if written == 0 {
            unsafe { funlockfile(file) };
            return false;
        }
        remaining -= written;
        data = unsafe { data.add(written) };
    }
    unsafe { funlockfile(file) };

    unsafe { ghc_rust_eventlog_flush() };
    true
}

/// Flush the file if it is open.
///
/// # Safety
///
/// Initialization and shutdown must be serialized with this call.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_eventlog_flush() {
    let file = EVENT_LOG_FILE.load(Relaxed);
    if !file.is_null() {
        unsafe { fflush(file) };
    }
}

/// Close the file and destroy the writer mutex.
///
/// # Safety
///
/// The writer must be initialized. No other writer callback may run during
/// shutdown.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_eventlog_stop() {
    let file = EVENT_LOG_FILE.load(Relaxed);
    if !file.is_null() {
        unsafe { fclose(file) };
        EVENT_LOG_FILE.store(ptr::null_mut(), Relaxed);
    }
}
