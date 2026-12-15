#![no_std]

use core::ffi::{c_char, c_void};
#[cfg(ghc_rts_threaded)]
use core::mem::size_of;
#[cfg(ghc_rts_threaded)]
use core::ptr;
#[cfg(ghc_rts_threaded)]
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("CAPS_RESIZE_NATIVE_LAYOUT_RS"));

unsafe extern "C" {
    fn errorBelch(format: *const c_char, ...);
    #[cfg(ghc_rts_threaded)]
    fn barf(format: *const c_char, ...) -> !;
}

#[cfg(ghc_rts_threaded)]
#[repr(C)]
struct PendingSync {
    sync_type: u32,
    idle: *mut bool,
    task: *mut u8,
}

#[cfg(ghc_rts_threaded)]
const _: [(); SYNC_SIZE] = [(); size_of::<PendingSync>()];

#[cfg(ghc_rts_threaded)]
unsafe extern "C" {
    static mut capabilities: *mut *mut u8;
    static n_capabilities: u32;
    static mut enabled_capabilities: u32;
    static max_n_capabilities: u32;
    static mut pending_sync: *mut PendingSync;
    static mut sm_mutex: u8;
    fn rts_lock() -> *mut u8;
    fn rts_unlock(cap: *mut u8);
    fn yieldCapability(cap: *mut *mut u8, task: *mut u8, gc_allowed: bool) -> bool;
    fn waitForCapability(cap: *mut *mut u8, task: *mut u8);
    fn releaseCapability(cap: *mut u8);
    fn interruptAllCapabilities();
    fn ghc_rust_schedule_signal_sync_finished();
    fn sched_yield() -> i32;
    fn moreCapabilities(from: u32, to: u32);
    fn storageAddCapabilities(from: u32, to: u32);
    fn tracingAddCapabilities(from: u32, to: u32);
    fn notifyIOManagerCapabilitiesChanged(manager: *mut u8, cap: *mut *mut u8);
    fn pthread_mutex_lock(mutex: *mut c_void) -> i32;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> i32;
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[cfg(ghc_rts_threaded)]
#[inline]
unsafe fn cap_at(index: u32) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index as usize)).load(Ordering::Relaxed) }
}

#[cfg(ghc_rts_threaded)]
unsafe fn stop_all_capabilities(cap: &mut *mut u8, task: *mut u8) -> u32 {
    let sync = PendingSync {
        sync_type: SYNC_OTHER_VALUE as u32,
        idle: ptr::null_mut(),
        task,
    };
    unsafe {
        let pending = AtomicPtr::from_ptr(&raw mut pending_sync);
        loop {
            if pending
                .compare_exchange(
                    ptr::null_mut(),
                    (&raw const sync).cast_mut(),
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                )
                .is_ok()
            {
                break;
            }
            while !pending.load(Ordering::SeqCst).is_null() {
                if (*cap).is_null() {
                    sched_yield();
                } else {
                    yieldCapability(cap, task, true);
                }
            }
        }
        interruptAllCapabilities();
        let count =
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed);
        let mut last = ptr::null_mut();
        for index in 0..count {
            let mut other = cap_at(index);
            last = other;
            if other != *cap {
                write(task, TASK_CAP, other);
                waitForCapability(&raw mut other, task);
                if read::<u32>(other, CAP_NO) != index {
                    barf(c"setNumCapabilities: acquired wrong capability".as_ptr());
                }
            }
        }
        if (*cap).is_null() {
            *cap = last;
        }
        write(task, TASK_CAP, *cap);
        pending.store(ptr::null_mut(), Ordering::Release);
        ghc_rust_schedule_signal_sync_finished();
        count
    }
}

/// Stop every existing capability for a global process operation.
///
/// # Safety
///
/// `cap_slot` points to a capability owned by `task`.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_stop_all_capabilities(
    cap_slot: *mut *mut u8,
    task: *mut u8,
) -> u32 {
    unsafe {
        let mut cap = cap_slot.read();
        let count = stop_all_capabilities(&mut cap, task);
        cap_slot.write(cap);
        count
    }
}

#[cfg(ghc_rts_threaded)]
unsafe fn release_other_capabilities(cap: *mut u8, task: *mut u8, count: u32) {
    unsafe {
        for index in 0..count {
            let other = cap_at(index);
            if other != cap {
                write(task, TASK_CAP, other);
                releaseCapability(other);
            }
        }
        write(task, TASK_CAP, cap);
    }
}

/// Release every capability except `keep_cap` after a global stop.
///
/// # Safety
///
/// `task` owns all `count` capabilities. `keep_cap` is null or one of them.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_release_all_capabilities(
    count: u32,
    keep_cap: *mut u8,
    task: *mut u8,
) {
    unsafe { release_other_capabilities(keep_cap, task, count) }
}

// Note [Native capability resize]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A resize holds every existing capability while it changes the enabled set.
// The capability pointer table has fixed capacity. A decrease disables
// capabilities and keeps their storage for later reuse.

/// Change the enabled capability count after a global scheduler sync.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setNumCapabilities(mut requested: u32) {
    unsafe {
        if requested == AtomicU32::from_ptr(&raw mut enabled_capabilities).load(Ordering::Relaxed) {
            return;
        }
        if requested == 0 {
            errorBelch(c"setNumCapabilities: Capability count must be positive".as_ptr());
            return;
        }
        if requested > max_n_capabilities {
            errorBelch(
                c"setNumCapabilities: Capability count exceeds the maximum %u; clamping".as_ptr(),
                max_n_capabilities,
            );
            requested = max_n_capabilities;
        }

        let mut cap = rts_lock();
        let task = read::<*mut u8>(cap, CAP_RUNNING_TASK);
        let old_count = stop_all_capabilities(&mut cap, task);
        let enabled = AtomicU32::from_ptr(&raw mut enabled_capabilities).load(Ordering::Relaxed);

        if requested < enabled {
            for index in requested..enabled {
                write(cap_at(index), CAP_DISABLED, true);
            }
            AtomicU32::from_ptr(&raw mut enabled_capabilities).store(requested, Ordering::Relaxed);
        } else {
            let mut index = enabled;
            while index < requested && index < old_count {
                write(cap_at(index), CAP_DISABLED, false);
                index += 1;
            }
            AtomicU32::from_ptr(&raw mut enabled_capabilities).store(index, Ordering::Relaxed);
            if requested > old_count {
                tracingAddCapabilities(old_count, requested);
                moreCapabilities(old_count, requested);
                let mutex = (&raw mut sm_mutex).cast();
                if pthread_mutex_lock(mutex) != 0 {
                    barf(c"setNumCapabilities: storage lock failed".as_ptr());
                }
                storageAddCapabilities(old_count, requested);
                if pthread_mutex_unlock(mutex) != 0 {
                    barf(c"setNumCapabilities: storage unlock failed".as_ptr());
                }
                AtomicU32::from_ptr((&raw const n_capabilities).cast_mut())
                    .store(requested, Ordering::Relaxed);
                AtomicU32::from_ptr(&raw mut enabled_capabilities)
                    .store(requested, Ordering::Relaxed);
            }
        }

        release_other_capabilities(cap, task, old_count);
        let manager = read::<*mut u8>(cap, CAP_IOMGR);
        notifyIOManagerCapabilitiesChanged(manager, &raw mut cap);
        rts_unlock(cap);
    }
}

/// Keep the single capability in the nonthreaded RTS.
#[cfg(not(ghc_rts_threaded))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setNumCapabilities(requested: u32) {
    if requested != 1 {
        unsafe {
            errorBelch(c"setNumCapabilities: not supported in the non-threaded RTS".as_ptr())
        };
    }
}
