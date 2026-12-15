use core::ffi::{c_char, c_int, c_void};
use core::ptr;

core::arch::global_asm!(
    ".hidden ghc_rust_map_memory",
    ".hidden ghc_rust_decommit_memory",
);

// OSMem.c checks these Linux constants before it calls Rust.
const RESERVE: c_int = 1;
const COMMIT: c_int = 2;
const PROT_NONE: c_int = 0;
const PROT_READ_WRITE: c_int = 3;
const MAP_PRIVATE_ANON: c_int = 0x22;
const MAP_FIXED: c_int = 0x10;
const MAP_NORESERVE: c_int = 0x4000;
const MADV_WILLNEED: c_int = 3;
const MADV_DONTNEED: c_int = 4;
const MADV_FREE: c_int = 8;
const MADV_DONTDUMP: c_int = 16;
const MADV_DODUMP: c_int = 17;
const EPERM: c_int = 1;
const ENOMEM: c_int = 12;
const EINVAL: c_int = 22;

unsafe extern "C" {
    fn mmap(
        addr: *mut c_void,
        size: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: i64,
    ) -> *mut c_void;
    fn madvise(addr: *mut c_void, size: usize, advice: c_int) -> c_int;
    fn __errno_location() -> *mut c_int;
    fn sysErrorBelch(message: *const c_char, ...);
}

/// Reserve or commit a Linux heap mapping. Return null with errno on failure.
///
/// # Safety
///
/// For commit alone, the RTS must own the complete reservation at `addr`.
/// A reservation can use an address hint. A commit must replace exactly
/// the requested range.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_map_memory(
    addr: *mut c_void,
    size: usize,
    operation: c_int,
) -> *mut c_void {
    let commit = operation & COMMIT != 0;
    let prot = if commit { PROT_READ_WRITE } else { PROT_NONE };
    let flags = MAP_PRIVATE_ANON
        | match operation {
            RESERVE => MAP_NORESERVE,
            COMMIT => MAP_FIXED,
            _ => 0,
        };
    unsafe {
        let mut mapped = mmap(addr, size, prot, flags, -1, 0);
        if mapped.addr() == usize::MAX && *__errno_location() == EPERM {
            // Linux can reject a hint below mmap_min_addr (#7500).
            if !addr.is_null() && operation & RESERVE != 0 {
                mapped = mmap(ptr::null_mut(), size, prot, flags, -1, 0);
            }
            if mapped.addr() == usize::MAX && *__errno_location() == EPERM {
                *__errno_location() = ENOMEM;
            }
        }
        if mapped.addr() == usize::MAX {
            return ptr::null_mut();
        }
        if commit {
            madvise(mapped, size, MADV_WILLNEED);
            madvise(mapped, size, MADV_DODUMP);
        } else {
            madvise(mapped, size, MADV_DONTNEED);
            madvise(mapped, size, MADV_DONTDUMP);
        }
        mapped
    }
}

/// Release unused pages. See Note [MADV_FREE and MADV_DONTNEED] in OSMem.c.
///
/// # Safety
///
/// The RTS owns the mapped range and no longer needs its contents.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_decommit_memory(addr: *mut c_void, size: usize, immediate: bool) {
    unsafe {
        let message = c"unable to decommit memory".as_ptr();
        if !immediate {
            if madvise(addr, size, MADV_FREE) >= 0 {
                return;
            }
            if *__errno_location() != EINVAL {
                sysErrorBelch(message);
            }
        }
        if madvise(addr, size, MADV_DONTNEED) < 0 {
            sysErrorBelch(message);
        }
    }
}
