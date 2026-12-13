use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::ptr::{copy_nonoverlapping, null_mut};

unsafe extern "C" {
    fn strlen(text: *const c_char) -> usize;
    fn strrchr(text: *const c_char, character: c_int) -> *mut c_char;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgCallocBytes(count: usize, size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
}

#[unsafe(no_mangle)]
static mut prog_argc: c_int = 0;
#[unsafe(no_mangle)]
static mut prog_argv: *mut *mut c_char = null_mut();
#[unsafe(no_mangle)]
static mut prog_name: *mut c_char = null_mut();
#[unsafe(no_mangle)]
static mut full_prog_argc: c_int = 0;
#[unsafe(no_mangle)]
static mut full_prog_argv: *mut *mut c_char = null_mut();
#[unsafe(no_mangle)]
static mut rts_argc: c_int = 0;
#[unsafe(no_mangle)]
static mut rts_argv: *mut *mut c_char = null_mut();
#[unsafe(no_mangle)]
static mut rts_argv_size: c_int = 0;

// Note [Argument vector ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The RTS owns copies of the program and full argument vectors.
// The program name borrows a suffix of the first program argument.
// The process environment is a separate borrowed POSIX vector.
unsafe fn copy_argument(argument: *const c_char) -> *mut c_char {
    unsafe {
        let length = strlen(argument);
        let copy = stgMallocBytes(length + 1, c"copyArg".as_ptr()).cast::<c_char>();
        copy_nonoverlapping(argument, copy, length + 1);
        copy
    }
}

unsafe fn copy_vector(count: c_int, argv: *const *mut c_char) -> *mut *mut c_char {
    unsafe {
        let copy = stgCallocBytes(
            count as usize + 1,
            size_of::<*mut c_char>(),
            c"copyArgv 1".as_ptr(),
        )
        .cast::<*mut c_char>();
        for index in 0..count as usize {
            copy.add(index).write(copy_argument(argv.add(index).read()));
        }
        copy
    }
}

unsafe fn free_vector(count: c_int, argv: *mut *mut c_char) {
    unsafe {
        if !argv.is_null() {
            for index in 0..count as usize {
                stgFree(argv.add(index).read().cast());
            }
            stgFree(argv.cast());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn getProgArgv(argc: *mut c_int, argv: *mut *mut *mut c_char) {
    unsafe {
        if !argc.is_null() {
            argc.write(prog_argc);
        }
        if !argv.is_null() {
            argv.write(prog_argv);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn setProgArgv(argc: c_int, argv: *const *mut c_char) {
    unsafe {
        free_vector(prog_argc, prog_argv);
        prog_argc = argc;
        prog_argv = copy_vector(argc, argv);
        let first = prog_argv.read();
        prog_name = if first.is_null() {
            c"".as_ptr().cast_mut()
        } else {
            let slash = strrchr(first, b'/' as c_int);
            if slash.is_null() { first } else { slash.add(1) }
        };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn setFullProgArgv(argc: c_int, argv: *const *mut c_char) {
    unsafe {
        full_prog_argc = argc;
        full_prog_argv = copy_vector(argc, argv);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn getFullProgArgv(argc: *mut c_int, argv: *mut *mut *mut c_char) {
    unsafe {
        if !argc.is_null() {
            argc.write(full_prog_argc);
        }
        if !argv.is_null() {
            argv.write(full_prog_argv);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn freeFullProgArgv() {
    unsafe {
        free_vector(full_prog_argc, full_prog_argv);
        full_prog_argc = 0;
        full_prog_argv = null_mut();
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn freeRtsArgs() {
    unsafe {
        freeFullProgArgv();
        free_vector(prog_argc, prog_argv);
        prog_argc = 0;
        prog_argv = null_mut();
        prog_name = null_mut();
        free_vector(rts_argc, rts_argv);
        rts_argc = 0;
        rts_argv = null_mut();
        rts_argv_size = 0;
    }
}
