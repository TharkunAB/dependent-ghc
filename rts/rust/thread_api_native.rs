#![no_std]

use core::ffi::{c_int, c_void};

include!(env!("THREAD_API_LAYOUT_RS"));

// Note [Thread API field layout]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The public thread API receives a pointer to a TSO. The TSO layout depends
// on the RTS way. Hadrian measures the fields in the matching C headers.

#[inline]
unsafe fn thread_id(tso: *const c_void) -> u64 {
    unsafe { tso.cast::<u8>().add(TSO_ID).cast::<u64>().read() }
}

#[inline]
unsafe fn thread_flags(tso: *mut c_void) -> *mut u32 {
    tso.cast::<u8>().wrapping_add(TSO_FLAGS).cast()
}

/// Compare two thread pointers for equality.
#[unsafe(no_mangle)]
pub extern "C" fn eq_thread(left: *const c_void, right: *const c_void) -> bool {
    left == right
}

/// Compare the IDs of two different threads.
///
/// # Safety
///
/// Both pointers must refer to valid TSOs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cmp_thread(left: *const c_void, right: *const c_void) -> c_int {
    if left == right {
        return 0;
    }
    if unsafe { thread_id(left) } < unsafe { thread_id(right) } {
        -1
    } else {
        1
    }
}

/// Read a TSO's public thread ID.
///
/// # Safety
///
/// `tso` must refer to a valid TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_getThreadId(tso: *const c_void) -> u64 {
    unsafe { thread_id(tso) }
}

/// Enable the allocation limit for a TSO owned by the caller.
///
/// # Safety
///
/// `tso` must refer to a valid TSO. The caller must own its flags field.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableThreadAllocationLimit(tso: *mut c_void) {
    unsafe {
        let flags = thread_flags(tso);
        flags.write(flags.read() | TSO_ALLOC_LIMIT_FLAG as u32);
    }
}

/// Disable the allocation limit for a TSO owned by the caller.
///
/// # Safety
///
/// `tso` must refer to a valid TSO. The caller must own its flags field.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableThreadAllocationLimit(tso: *mut c_void) {
    unsafe {
        let flags = thread_flags(tso);
        flags.write(flags.read() & !(TSO_ALLOC_LIMIT_FLAG as u32));
    }
}
