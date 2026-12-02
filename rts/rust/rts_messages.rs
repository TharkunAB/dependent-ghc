use core::ffi::{c_char, c_uint, c_void};

unsafe extern "C" {
    fn barf(format: *const c_char, ...) -> !;
    fn errorBelch(format: *const c_char, ...);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn sbarf(message: *const c_char) -> ! {
    unsafe { barf(c"%s".as_ptr(), message) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn pbarf(format: *const c_char, ptr: *mut c_void) -> ! {
    unsafe { barf(format, ptr) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ssbarf(format: *const c_char, message: *const c_char) -> ! {
    unsafe { barf(format, message) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _assertFail(filename: *const c_char, line: c_uint) -> ! {
    unsafe {
        barf(
            c"ASSERTION FAILED: file %s, line %u\n".as_ptr(),
            filename,
            line,
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn _warnFail(filename: *const c_char, line: c_uint) {
    unsafe {
        errorBelch(
            c"ASSERTION FAILED: file %s, line %u\n".as_ptr(),
            filename,
            line,
        )
    };
}
