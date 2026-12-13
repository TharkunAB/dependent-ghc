use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn posix_memalign(ptr: *mut *mut c_void, align: usize, size: usize) -> c_int;
    fn ghc_rust_report_malloc_failure(size: usize, label: *const c_char);
    fn stg_exit(code: c_int) -> !;
}

// Use the configured failure hook before terminating the process.
unsafe fn allocation_failed(size: usize, label: *const c_char) -> ! {
    unsafe {
        ghc_rust_report_malloc_failure(size, label);
        stg_exit(254)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void {
    unsafe {
        let ptr = malloc(size);
        if ptr.is_null() && size != 0 {
            allocation_failed(size, label);
        }
        ptr
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgCallocBytes(
    count: usize,
    size: usize,
    label: *const c_char,
) -> *mut c_void {
    unsafe {
        let ptr = calloc(count, size);
        if ptr.is_null() {
            allocation_failed(count.wrapping_mul(size), label);
        }
        ptr
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgReallocBytes(
    ptr: *mut c_void,
    size: usize,
    label: *const c_char,
) -> *mut c_void {
    unsafe {
        let grown = realloc(ptr, size);
        if grown.is_null() {
            allocation_failed(size, label);
        }
        grown
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgMallocAlignedBytes(
    size: usize,
    align: usize,
    label: *const c_char,
) -> *mut c_void {
    unsafe {
        let mut ptr = core::ptr::null_mut();
        if posix_memalign(&raw mut ptr, align, size) != 0 {
            if size == 0 {
                return core::ptr::null_mut();
            }
            allocation_failed(size, label);
        }
        ptr
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgFree(ptr: *mut c_void) {
    unsafe { free(ptr) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgFreeAligned(ptr: *mut c_void) {
    unsafe { free(ptr) }
}
