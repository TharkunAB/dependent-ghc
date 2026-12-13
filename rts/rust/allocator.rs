use core::ffi::{c_char, c_int, c_void};

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(count: usize, size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
    fn posix_memalign(ptr: *mut *mut c_void, align: usize, size: usize) -> c_int;
    fn write(fd: c_int, buf: *const c_void, len: usize) -> isize;
    fn exit(code: c_int) -> !;
}

// Note [MVP allocator failure]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Use the host allocator for the first native Rust RTS.
// The C RTS calls a configurable allocation failure hook.
// The Rust RTS writes the allocation label and exits on a nonzero failure.
unsafe fn allocation_failed(label: *const c_char) -> ! {
    unsafe {
        let prefix = b"RTS allocation failed: ";
        write(2, prefix.as_ptr().cast(), prefix.len());
        if !label.is_null() {
            let mut len = 0;
            while *label.add(len) != 0 {
                len += 1;
            }
            write(2, label.cast(), len);
        }
        write(2, c"\n".as_ptr().cast(), 1);
        exit(254)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void {
    unsafe {
        let ptr = malloc(size);
        if ptr.is_null() && size != 0 {
            allocation_failed(label);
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
            allocation_failed(label);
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
            allocation_failed(label);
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
            allocation_failed(label);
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
