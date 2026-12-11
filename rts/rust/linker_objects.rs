use core::ffi::{c_char, c_int, c_void};
use core::ptr;

unsafe extern "C" {
    fn strcmp(left: *const c_char, right: *const c_char) -> c_int;
}

core::arch::global_asm!(
    ".hidden ghc_rust_find_object_by_path\n.hidden ghc_rust_object_load_status\n.hidden ghc_rust_symbol_type_string"
);

/// Find the first object with the given path and an allowed status.
///
/// # Safety
///
/// `head` must start a valid object list. Each object must contain readable
/// pointer fields at `next_offset` and `name_offset` and a readable `int`
/// at `status_offset`. Each name and `path` must be a NUL-terminated string.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_find_object_by_path(
    mut head: *mut u8,
    path: *const c_char,
    next_offset: usize,
    name_offset: usize,
    status_offset: usize,
    skip_unloaded: bool,
    unloaded_status: c_int,
) -> *mut c_void {
    unsafe {
        while !head.is_null() {
            let name = head.add(name_offset).cast::<*const c_char>().read();
            let matches = strcmp(name, path) == 0;
            if matches
                && (!skip_unloaded
                    || head.add(status_offset).cast::<c_int>().read() != unloaded_status)
            {
                return head.cast();
            }
            head = head.add(next_offset).cast::<*mut u8>().read();
        }
    }
    ptr::null_mut()
}

/// Return an object's load status, or `not_loaded_status` if no path matches.
///
/// # Safety
///
/// `head` and `path` must meet the requirements of
/// `ghc_rust_find_object_by_path`.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_object_load_status(
    head: *mut u8,
    path: *const c_char,
    next_offset: usize,
    name_offset: usize,
    status_offset: usize,
    not_loaded_status: c_int,
) -> c_int {
    let object = unsafe {
        ghc_rust_find_object_by_path(
            head,
            path,
            next_offset,
            name_offset,
            status_offset,
            false,
            0,
        )
    };
    if object.is_null() {
        not_loaded_status
    } else {
        unsafe {
            object
                .cast::<u8>()
                .add(status_offset)
                .cast::<c_int>()
                .read()
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_symbol_type_string(kind: c_int) -> *const c_char {
    if kind & 1 != 0 {
        c"code".as_ptr()
    } else if kind & 2 != 0 {
        c"data".as_ptr()
    } else if kind & 4 != 0 {
        c"indirect-data".as_ptr()
    } else {
        ptr::null()
    }
}
