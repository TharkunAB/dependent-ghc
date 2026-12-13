#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("DEBUGGER_FLAG_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut rts_stop_next_breakpoint: c_int = 0;
#[unsafe(no_mangle)]
pub static mut rts_stop_on_exception: c_int = 0;
#[unsafe(no_mangle)]
pub static mut rts_breakpoint_io_action: *mut c_void = ptr::null_mut();

unsafe extern "C" {
    static stg_MSG_UPD_TSO_FLAG_info: u8;
    fn rts_unsafeGetMyCapability() -> *mut u8;
    #[cfg(ghc_rts_threaded)]
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    #[cfg(ghc_rts_threaded)]
    fn sendMessage(from: *mut u8, to: *mut u8, message: *mut u8);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

// Note [Thread debugger flag ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The capability that owns a TSO changes its flags. Send a message when
// the caller owns another capability. The receiver checks ownership again.

/// Set or clear a debugger flag on the TSO's owning capability.
///
/// # Safety
///
/// `from` is owned by the caller. `tso` is a live TSO.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updThreadFlag(from: *mut u8, tso: *mut u8, flag: u32, set: c_int) {
    unsafe {
        #[cfg(ghc_rts_threaded)]
        {
            let owner = AtomicPtr::from_ptr(tso.add(TSO_CAP).cast()).load(Ordering::Relaxed);
            if from != owner {
                let message = allocate(from, UPD_MESSAGE_WORDS);
                write(message, MSG_TSO, tso);
                write(message, MSG_FLAG, flag as usize);
                write(message, MSG_SET, set as usize);
                AtomicPtr::from_ptr(message.add(MSG_INFO).cast()).store(
                    ptr::addr_of!(stg_MSG_UPD_TSO_FLAG_info).cast_mut(),
                    Ordering::Release,
                );
                sendMessage(from, owner, message);
                return;
            }
        }
        #[cfg(not(ghc_rts_threaded))]
        let _ = from;
        let old = read::<u32>(tso, TSO_FLAGS);
        write(
            tso,
            TSO_FLAGS,
            if set != 0 { old | flag } else { old & !flag },
        );
    }
}

/// Set a flag on a TSO.
///
/// # Safety
///
/// `from` and `tso` follow `updThreadFlag` ownership rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setThreadFlag(from: *mut u8, tso: *mut u8, flag: u32) {
    unsafe { updThreadFlag(from, tso, flag, 1) }
}

/// Clear a flag on a TSO.
///
/// # Safety
///
/// `from` and `tso` follow `updThreadFlag` ownership rules.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unsetThreadFlag(from: *mut u8, tso: *mut u8, flag: u32) {
    unsafe { updThreadFlag(from, tso, flag, 0) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableStopNextBreakpointAll() {
    unsafe { rts_stop_next_breakpoint = 1 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableStopNextBreakpointAll() {
    unsafe { rts_stop_next_breakpoint = 0 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableStopOnExceptionAll() {
    unsafe { rts_stop_on_exception = 1 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableStopOnExceptionAll() {
    unsafe { rts_stop_on_exception = 0 }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableStopNextBreakpoint(tso: *mut u8) {
    unsafe {
        setThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_NEXT_BREAKPOINT_FLAG as u32,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableStopNextBreakpoint(tso: *mut u8) {
    unsafe {
        unsetThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_NEXT_BREAKPOINT_FLAG as u32,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableStopAfterReturn(tso: *mut u8) {
    unsafe {
        setThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_AFTER_RETURN_FLAG as u32,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableStopAfterReturn(tso: *mut u8) {
    unsafe {
        unsetThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_AFTER_RETURN_FLAG as u32,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_enableStopOnException(tso: *mut u8) {
    unsafe {
        setThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_ON_EXCEPTION_FLAG as u32,
        )
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_disableStopOnException(tso: *mut u8) {
    unsafe {
        unsetThreadFlag(
            rts_unsafeGetMyCapability(),
            tso,
            STOP_ON_EXCEPTION_FLAG as u32,
        )
    }
}
