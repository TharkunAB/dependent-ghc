#![no_std]

use core::ffi::{c_char, c_int, c_void};
#[cfg(not(ghc_rts_threaded))]
use core::ptr;

include!(env!("IO_MANAGER_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    static iomgr_type: c_int;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    #[cfg(not(ghc_rts_threaded))]
    fn stgFree(address: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(not(ghc_rts_threaded))]
    static stg_TIMEOUT_QUEUE_EMPTY_closure: u8;
    #[cfg(not(ghc_rts_threaded))]
    fn initClosureTable(table: *mut c_void, mode: c_int);
    #[cfg(not(ghc_rts_threaded))]
    fn ghc_rust_new_fd_wakeup(flags: c_int, read_fd: *mut c_int, write_fd: *mut c_int) -> c_int;
    #[cfg(not(ghc_rts_threaded))]
    fn ghc_rust_close_fd_wakeup(fd: c_int);
    #[cfg(not(ghc_rts_threaded))]
    fn ghc_rust_poll_new(fd: c_int, events: i16) -> *mut c_void;
    #[cfg(not(ghc_rts_threaded))]
    fn stg_exit(status: c_int) -> !;
    #[cfg(not(ghc_rts_threaded))]
    fn sysErrorBelch(format: *const c_char, ...);
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[cfg(not(ghc_rts_threaded))]
#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

// Note [Native per-capability I/O manager]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The configured host selects MIO in threaded ways and poll otherwise.
// Capability initialization calls this code before GC storage starts.
// The poll path uses host memory for its descriptor table and a static
// closure for its empty timeout queue.

/// Allocate an I/O manager and store its owning capability.
///
/// # Safety
///
/// `cap` must point to a live capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocCapabilityIOManager(cap: *mut u8) -> *mut u8 {
    unsafe {
        let manager =
            stgMallocBytes(IOMGR_BYTES, c"allocCapabilityIOManager".as_ptr()).cast::<u8>();
        write(manager, IOMGR_CAP, cap);
        manager
    }
}

/// Initialize the selected I/O manager for one capability.
///
/// # Safety
///
/// `manager` must be a live manager. Its capability must be initialized.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initCapabilityIOManager(manager: *mut u8) {
    unsafe {
        if iomgr_type != IO_MANAGER_DEFAULT_VALUE as c_int {
            barf(c"initCapabilityIOManager: unsupported I/O manager".as_ptr());
        }
        #[cfg(ghc_rts_threaded)]
        write(manager, IOMGR_CONTROL_FD, -1i32);
        #[cfg(not(ghc_rts_threaded))]
        {
            initClosureTable(
                manager.add(IOMGR_AIOP_TABLE).cast(),
                CLOSURE_TABLE_COMPACT_VALUE as c_int,
            );
            write(
                manager,
                IOMGR_TIMEOUT_QUEUE,
                ptr::addr_of!(stg_TIMEOUT_QUEUE_EMPTY_closure).cast_mut(),
            );
            let mut fd_r = -1;
            let mut fd_w = -1;
            if ghc_rust_new_fd_wakeup(EVENTFD_FLAGS as c_int, &raw mut fd_r, &raw mut fd_w) < 0 {
                sysErrorBelch(c"newFdWakeup eventfd()".as_ptr());
                stg_exit(1);
            }
            write(manager, IOMGR_INTERRUPT_FD_R, fd_r);
            write(manager, IOMGR_INTERRUPT_FD_W, fd_w);
            let full = ghc_rust_poll_new(fd_r, POLLIN_VALUE as i16);
            write(manager, IOMGR_FULL_POLL_TABLE, full);
            write(manager, IOMGR_AIOP_POLL_TABLE, full.add(POLL_FD_BYTES));
        }
    }
}

/// Release host resources owned by one I/O manager.
///
/// # Safety
///
/// `manager` must be initialized. The caller must stop its I/O work first.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeCapabilityIOManager(manager: *mut u8) {
    #[cfg(not(ghc_rts_threaded))]
    unsafe {
        let full = read::<*mut c_void>(manager, IOMGR_FULL_POLL_TABLE);
        stgFree(full);
        let fd_r = read::<c_int>(manager, IOMGR_INTERRUPT_FD_R);
        let fd_w = read::<c_int>(manager, IOMGR_INTERRUPT_FD_W);
        ghc_rust_close_fd_wakeup(fd_r);
        if fd_w != fd_r {
            ghc_rust_close_fd_wakeup(fd_w);
        }
    }
    #[cfg(ghc_rts_threaded)]
    let _ = manager;
}
