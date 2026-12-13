use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr::{copy, copy_nonoverlapping, null_mut};

unsafe extern "C" {
    fn strnlen(s: *const c_char, maxlen: usize) -> usize;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn ghc_rust_tso_stack_bytes(tso: *const u8) -> usize;
    fn ghc_rust_report_stack_overflow(stack_size: usize);
    fn ghc_rust_report_heap_overflow();
    fn stg_exit(code: c_int) -> !;
    fn raise(signal: c_int) -> c_int;
    fn time(value: *mut i64) -> i64;
    fn ctime_r(value: *const i64, buffer: *mut c_char) -> *mut c_char;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reportStackOverflow(tso: *const u8) {
    unsafe { ghc_rust_report_stack_overflow(ghc_rust_tso_stack_bytes(tso)) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reportHeapOverflow() {
    unsafe { ghc_rust_report_heap_overflow() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn exitHeapOverflow() -> ! {
    unsafe {
        reportHeapOverflow();
        stg_exit(251)
    }
}

core::arch::global_asm!(".hidden stgStrndup");
core::arch::global_asm!(".hidden showStgWord64");
core::arch::global_asm!(".hidden ghc_rust_drop_extension");

/// Remove a matching suffix from a mutable path.
///
/// The suffix must be shorter than the path, as in the C entry.
///
/// # Safety
///
/// Both pointers must reference terminated strings. `path` must be writable.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_drop_extension(path: *mut c_char, extension: *const c_char) {
    unsafe {
        let path_bytes = CStr::from_ptr(path).to_bytes();
        let suffix = CStr::from_ptr(extension).to_bytes();
        if suffix.len() < path_bytes.len() && path_bytes.ends_with(suffix) {
            path.add(path_bytes.len() - suffix.len()).write(0);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn dropExtension(path: *mut c_char, extension: *const c_char) {
    unsafe { ghc_rust_drop_extension(path, extension) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn genericRaise(signal: c_int) -> c_int {
    unsafe { raise(signal) }
}

#[unsafe(no_mangle)]
extern "C" fn checkFPUStack() {
    // The x86-64 ABI does not use the x87 register stack for arguments.
}

#[unsafe(no_mangle)]
extern "C" fn rts_isProfiled() -> c_int {
    c_int::from(cfg!(ghc_rts_profiling))
}

#[unsafe(no_mangle)]
extern "C" fn rts_isDynamic() -> c_int {
    c_int::from(cfg!(ghc_rts_dynamic))
}

#[unsafe(no_mangle)]
extern "C" fn rts_isThreaded() -> c_int {
    c_int::from(cfg!(ghc_rts_threaded))
}

#[unsafe(no_mangle)]
extern "C" fn rts_isDebugged() -> c_int {
    c_int::from(cfg!(ghc_rts_debug))
}

#[unsafe(no_mangle)]
extern "C" fn rts_isTracing() -> c_int {
    1
}

static mut TIME_NOW: i64 = 0;
static mut TIME_STRING: [u8; 26] = [0; 26];

// Match the once-per-process timestamp used in profiling reports.
#[unsafe(no_mangle)]
unsafe extern "C" fn time_str() -> *mut c_char {
    unsafe {
        let now = &raw mut TIME_NOW;
        let output = (&raw mut TIME_STRING).cast::<c_char>();
        if now.read() == 0 {
            time(now);
            ctime_r(now, output);
            copy(output.add(19), output.add(16), 7);
            output.add(21).write(0);
        }
        output
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgStrndup(s: *const c_char, limit: usize) -> *mut c_char {
    unsafe {
        let len = strnlen(s, limit);
        let dest = stgMallocBytes(len.wrapping_add(1), c"stgStrndup".as_ptr()).cast::<c_char>();
        if dest.is_null() {
            return null_mut();
        }
        if len != 0 {
            copy_nonoverlapping(s, dest, len);
        }
        dest.add(len).write(0);
        dest
    }
}

// Note [Word64 formatting buffer]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A Word64 has at most 20 decimal digits. Grouping adds at most 6 commas.
// The caller supplies space for those 26 bytes and a final zero byte.
#[unsafe(no_mangle)]
unsafe extern "C" fn showStgWord64(mut value: u64, out: *mut c_char, commas: bool) -> *mut c_char {
    let mut reversed = [0_u8; 26];
    let mut len = 0;
    let mut group = 0;

    loop {
        unsafe {
            reversed
                .as_mut_ptr()
                .add(len)
                .write(b'0' + (value % 10) as u8)
        };
        len += 1;
        group += 1;
        value /= 10;
        if value == 0 {
            break;
        }
        if commas && group == 3 {
            unsafe { reversed.as_mut_ptr().add(len).write(b',') };
            len += 1;
            group = 0;
        }
    }

    for i in 0..len {
        unsafe {
            out.add(i)
                .write(*reversed.as_ptr().add(len - i - 1) as c_char)
        };
    }
    unsafe { out.add(len).write(0) };
    out
}
