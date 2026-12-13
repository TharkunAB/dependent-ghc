#![no_std]

use core::ffi::{c_char, c_int};
use core::ptr;

include!(env!("IO_MANAGER_SELECT_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    fn barf(format: *const c_char, ...) -> !;
}

#[unsafe(no_mangle)]
pub static mut iomgr_type: c_int = 0;

#[unsafe(no_mangle)]
pub static mut rts_IOManagerFeatures: usize = 1usize << 31;

// Note [Native I/O manager selection]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// This host configures MIO for threaded ways and poll for other ways. The
// Rust RTS accepts the automatic choice while its flags parser rejects I/O
// manager overrides. Selection runs before any Haskell I/O manager starts.

/// Select the configured I/O manager for this RTS way.
///
/// # Safety
///
/// RTS flag setup must finish before this call. No capability may be running.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn selectIOManager() {
    let flag = unsafe {
        ptr::addr_of!(RtsFlags)
            .cast::<u8>()
            .add(MISC_IO_MANAGER)
            .cast::<c_int>()
            .read_unaligned()
    };
    if flag != IO_FLAG_AUTO as c_int {
        unsafe { barf(c"selectIOManager: none selected: %d".as_ptr(), flag) };
    }
    unsafe {
        if cfg!(ghc_rts_threaded) {
            iomgr_type = IO_MANAGER_DEFAULT_VALUE as c_int;
            rts_IOManagerFeatures = 0;
        } else {
            iomgr_type = IO_MANAGER_DEFAULT_VALUE as c_int;
            rts_IOManagerFeatures = IO_FEATURE_IN_RTS;
        }
    }
}

/// Return the name of the selected I/O manager.
///
/// # Safety
///
/// The caller must select an I/O manager first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn showIOManager() -> *const c_char {
    let selected = unsafe { iomgr_type } as usize;
    if selected != IO_MANAGER_DEFAULT_VALUE {
        unsafe { barf(c"showIOManager: %d".as_ptr(), selected as c_int) };
    }
    if cfg!(ghc_rts_threaded) {
        c"mio".as_ptr()
    } else {
        c"poll".as_ptr()
    }
}
