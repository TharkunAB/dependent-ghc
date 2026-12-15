#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::null_mut;

// Note [Native linker memory protection]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Linux maps linker pages as writable first. The linker changes code pages
// to read-execute after it writes the code. These values match the native
// x86-64 Linux headers and the MemoryAccess enum in linker/MMap.h.
const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const PROT_EXEC: c_int = 4;
const MAP_PRIVATE: c_int = 2;
const MAP_ANONYMOUS: c_int = 0x20;

unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(addr: *mut c_void, len: usize) -> c_int;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
    fn sysErrorBelch(message: *const c_char, ...);
    fn barf(message: *const c_char, ...) -> !;
}

#[inline]
fn protection(mode: c_int) -> c_int {
    match mode {
        0 => 0,
        1 => PROT_READ,
        2 | 3 => PROT_READ | PROT_WRITE,
        4 => PROT_READ | PROT_EXEC,
        5 => PROT_READ | PROT_WRITE | PROT_EXEC,
        _ => unsafe { barf(c"invalid MemoryAccess".as_ptr()) },
    }
}

/// Map writable anonymous memory for an RTS executable page.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mmapAnon(bytes: usize) -> *mut c_void {
    let result = unsafe {
        mmap(
            null_mut(),
            bytes,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    if result.addr() == usize::MAX {
        unsafe {
            sysErrorBelch(
                c"mmap %zx bytes at %p".as_ptr(),
                bytes,
                null_mut::<c_void>(),
            )
        };
        null_mut()
    } else {
        result
    }
}

/// Release a linker mapping and report an unmap failure.
///
/// # Safety
///
/// `addr` and `bytes` must identify a live mapping. `caller` must be a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn munmapForLinker(addr: *mut c_void, bytes: usize, caller: *const c_char) {
    if unsafe { munmap(addr, bytes) } == -1 {
        unsafe { sysErrorBelch(c"munmap: %s".as_ptr(), caller) };
    }
}

/// Set the access mode of a linker mapping.
///
/// # Safety
///
/// `start` and `len` must identify mapped pages when `len` is not zero.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mprotectForLinker(start: *mut c_void, len: usize, mode: c_int) {
    if len == 0 {
        return;
    }
    if unsafe { mprotect(start, len, protection(mode)) } == -1 {
        unsafe {
            sysErrorBelch(
                c"mprotectForLinker: failed to protect %zd bytes at %p".as_ptr(),
                len,
                start,
            )
        };
    }
}

/// Complete code writes on native x86-64, which has coherent instruction caches.
#[unsafe(no_mangle)]
pub extern "C" fn flushExec(_len: usize, _exec_addr: *mut c_void) {}

/// Return no system DLL path on ELF platforms.
#[unsafe(no_mangle)]
pub extern "C" fn findSystemLibrary(_name: *const c_char) -> *mut c_char {
    null_mut()
}

/// Return no DLL search-path token on ELF platforms.
#[unsafe(no_mangle)]
pub extern "C" fn addLibrarySearchPath(_path: *const c_char) -> *mut c_void {
    null_mut()
}

/// Report that an ELF platform has no DLL search-path token to remove.
#[unsafe(no_mangle)]
pub extern "C" fn removeLibrarySearchPath(_token: *mut c_void) -> isize {
    0
}
