#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering};

include!(env!("MIO_NATIVE_LAYOUT_RS"));

const IO_MANAGER_DIE: u8 = 0xfe;

unsafe extern "C" {
    static iomgr_type: c_int;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut ghc_hs_iface: *mut u8;
    fn ghc_rust_timer_control_fd() -> c_int;
    fn ghc_rust_take_timer_control_fd() -> c_int;
    fn rts_lock() -> *mut u8;
    fn rts_unlock(cap: *mut u8);
    fn rts_evalIO(cap: *mut *mut u8, action: *mut u8, result: *mut *mut u8);
    fn write(fd: c_int, buffer: *const c_void, len: usize) -> isize;
    fn errorBelch(format: *const c_char, ...);
    fn sysErrorBelch(format: *const c_char, ...);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn send_shutdown(fd: c_int) {
    if fd >= 0 {
        let byte = IO_MANAGER_DIE;
        if unsafe { write(fd, (&raw const byte).cast(), 1) } == -1 {
            unsafe { sysErrorBelch(c"ioManagerDie: write".as_ptr()) };
        }
    }
}

/// Set one capability's MIO control descriptor.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setIOManagerControlFd(capability: u32, fd: c_int) {
    unsafe {
        let count =
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed);
        if capability >= count {
            errorBelch(
                c"warning: setIOManagerControlFd called with illegal capability number.".as_ptr(),
            );
            return;
        }
        let cap = capabilities.add(capability as usize).read();
        let manager: *mut u8 = read(cap, CAP_IOMGR);
        AtomicI32::from_ptr(manager.add(IOMGR_CONTROL_FD).cast()).store(fd, Ordering::Relaxed);
    }
}

/// Stop the timer manager and every capability's MIO worker.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ioManagerDie() {
    unsafe {
        send_shutdown(ghc_rust_take_timer_control_fd());
        let count =
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed);
        for index in 0..count {
            let cap = capabilities.add(index as usize).read();
            let manager: *mut u8 = read(cap, CAP_IOMGR);
            let fd = AtomicI32::from_ptr(manager.add(IOMGR_CONTROL_FD).cast())
                .swap(-1, Ordering::Relaxed);
            send_shutdown(fd);
        }
    }
}

/// Start the Haskell I/O manager on the current capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ioManagerStartCap(cap: *mut *mut u8) {
    unsafe {
        let action: *mut u8 = read(ghc_hs_iface, IFACE_ENSURE_IOMGR);
        rts_evalIO(cap, action, ptr::null_mut());
    }
}

/// Ensure that the Haskell I/O manager is running.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ioManagerStart() {
    unsafe {
        if ghc_rust_timer_control_fd() < 0 {
            let mut cap = rts_lock();
            ioManagerStartCap(&raw mut cap);
            rts_unlock(cap);
        }
    }
}

/// Start the selected POSIX MIO manager.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn startIOManager() {
    unsafe {
        if iomgr_type == IO_MANAGER_MIO_POSIX_VALUE as c_int {
            ioManagerStart();
        }
    }
}

/// Restart POSIX MIO after a process fork.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn restartIOManager(_manager: *mut u8, cap: *mut *mut u8) {
    unsafe {
        if iomgr_type == IO_MANAGER_MIO_POSIX_VALUE as c_int {
            ioManagerStartCap(cap);
        }
    }
}

/// Notify Haskell when the capability set changes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn notifyIOManagerCapabilitiesChanged(_manager: *mut u8, cap: *mut *mut u8) {
    unsafe {
        if iomgr_type == IO_MANAGER_MIO_POSIX_VALUE as c_int {
            let action: *mut u8 = read(ghc_hs_iface, IFACE_CAP_CHANGED);
            rts_evalIO(cap, action, ptr::null_mut());
        }
    }
}

/// Request MIO shutdown before the scheduler exits.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn stopIOManager() {
    unsafe {
        if iomgr_type == IO_MANAGER_MIO_POSIX_VALUE as c_int {
            ioManagerDie();
        }
    }
}

/// Complete MIO shutdown after the scheduler exits.
#[unsafe(no_mangle)]
pub extern "C" fn exitIOManager(_wait_threads: bool) {}

/// MIO keeps its event state in Haskell and has no RTS heap roots.
#[unsafe(no_mangle)]
pub extern "C" fn markCapabilityIOManager(
    _visitor: unsafe extern "C" fn(*mut c_void, *mut *mut u8),
    _user: *mut c_void,
    _manager: *mut u8,
) {
}

/// Reject Cmm delay requests for the Haskell MIO manager.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncDelay(_manager: *mut u8, _tso: *mut u8, _delay_us: isize) -> bool {
    unsafe {
        barf(
            c"syncDelay not supported for I/O manager %d".as_ptr(),
            iomgr_type,
        )
    }
}

/// Reject Cmm delay cancellation for the Haskell MIO manager.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncDelayCancel(_manager: *mut u8, _tso: *mut u8) {
    unsafe {
        barf(
            c"syncDelayCancel not supported for I/O manager %d".as_ptr(),
            iomgr_type,
        )
    }
}

/// Reject Cmm readiness requests for the Haskell MIO manager.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncIOWaitReady(
    _manager: *mut u8,
    _tso: *mut u8,
    _operation: c_int,
    _fd: isize,
) -> c_int {
    unsafe { barf(c"waitRead# / waitWrite# not available for current I/O manager".as_ptr()) }
}

/// Reject Cmm readiness cancellation for the Haskell MIO manager.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn syncIOCancel(_manager: *mut u8, _tso: *mut u8) {
    unsafe {
        barf(
            c"syncIOCancel not supported for I/O manager %d".as_ptr(),
            iomgr_type,
        )
    }
}
