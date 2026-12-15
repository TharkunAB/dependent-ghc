#![no_std]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("BLACKHOLE_QUEUE_LAYOUT_RS"));

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_IND_info: u8;
    static stg_TSO_info: u8;
    static stg_BLACKHOLE_info: u8;
    static __stg_EAGER_BLACKHOLE_info: u8;
    static stg_CAF_BLACKHOLE_info: u8;
    static stg_WHITEHOLE_info: u8;
    static stg_BLOCKING_QUEUE_CLEAN_info: u8;
    static stg_BLOCKING_QUEUE_DIRTY_info: u8;
    fn tryWakeupThread(cap: *mut c_void, tso: *mut c_void);
    fn ghc_rust_update_with_indirection(base: *mut u8, thunk: *mut u8, value: *mut u8);
    #[cfg(ghc_rts_debug)]
    fn stg_overwritingClosure(closure: *mut c_void);
}

#[inline]
unsafe fn field(base: *mut u8, offset: usize) -> *mut u8 {
    base.wrapping_add(offset)
}

#[inline]
unsafe fn read_ptr(base: *mut u8, offset: usize) -> *mut u8 {
    unsafe { field(base, offset).cast::<*mut u8>().read() }
}

#[inline]
unsafe fn load_info(closure: *mut u8) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(field(closure, CLOSURE_INFO).cast()).load(Ordering::Acquire) }
}

#[inline]
unsafe fn load_indirectee(closure: *mut u8, order: Ordering) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(field(closure, INDIRECTEE).cast()).load(order) }
}

#[inline]
fn is_blackhole_info(info: *mut u8) -> bool {
    info == ptr::addr_of!(stg_BLACKHOLE_info).cast_mut()
        || info == ptr::addr_of!(__stg_EAGER_BLACKHOLE_info).cast_mut()
        || info == ptr::addr_of!(stg_CAF_BLACKHOLE_info).cast_mut()
}

#[inline]
fn is_blackhole_or_whitehole(info: *mut u8) -> bool {
    is_blackhole_info(info) || info == ptr::addr_of!(stg_WHITEHOLE_info).cast_mut()
}

// Note [Blackhole queue traversal]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A blackhole can point to a blocking queue. The queue stays on the owning
// TSO until the thunk is updated. Wake its waiters if the thunk no longer
// points to that queue. A tagged blackhole result needs the same check.

unsafe fn wake_blocking_queue(cap: *mut c_void, bq: *mut u8) {
    unsafe {
        let sentinel = ptr::addr_of!(stg_END_TSO_QUEUE_closure) as *mut u8;
        let mut msg = read_ptr(bq, BQ_QUEUE);
        while msg != sentinel {
            let next = read_ptr(msg, MSG_LINK);
            if load_info(msg) != ptr::addr_of!(stg_IND_info).cast_mut() {
                tryWakeupThread(cap, read_ptr(msg, MSG_TSO).cast());
            }
            msg = next;
        }
        #[cfg(ghc_rts_debug)]
        stg_overwritingClosure(bq.cast());
        AtomicPtr::from_ptr(field(bq, CLOSURE_INFO).cast())
            .store(ptr::addr_of!(stg_IND_info).cast_mut(), Ordering::Relaxed);
    }
}

/// Wake queues whose blackhole no longer points to that queue.
///
/// # Safety
///
/// `cap` and `tso` must be live. The caller must own the TSO's queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn checkBlockingQueues(cap: *mut c_void, tso: *mut u8) {
    unsafe {
        let sentinel = ptr::addr_of!(stg_END_TSO_QUEUE_closure) as *mut u8;
        let mut bq = read_ptr(tso, TSO_BQ);
        while bq != sentinel {
            let next = read_ptr(bq, BQ_LINK);
            if load_info(bq) != ptr::addr_of!(stg_IND_info).cast_mut() {
                let bh = read_ptr(bq, BQ_BH).map_addr(|addr| addr & !7);
                let info = load_info(bh);
                let owner = load_indirectee(bh, Ordering::Relaxed);
                if !is_blackhole_info(info) || owner != bq {
                    wake_blocking_queue(cap, bq);
                }
            }
            bq = next;
        }
    }
}

/// Update a thunk and wake threads that waited for its result.
///
/// # Safety
///
/// `cap`, `tso`, `thunk`, and `value` must satisfy the native thunk update
/// contract. `cap` must own the active register table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateThunk(cap: *mut u8, tso: *mut u8, thunk: *mut u8, value: *mut u8) {
    unsafe {
        let base = cap.wrapping_add(CAP_REG_OFFSET);
        let info = load_info(thunk);
        if !is_blackhole_or_whitehole(info) {
            ghc_rust_update_with_indirection(base, thunk, value);
            return;
        }

        let previous = load_indirectee(thunk, Ordering::Acquire).map_addr(|addr| addr & !7);
        ghc_rust_update_with_indirection(base, thunk, value);
        if previous == tso {
            return;
        }
        let previous_info = load_info(previous);
        if previous_info == ptr::addr_of!(stg_TSO_info).cast_mut() {
            checkBlockingQueues(cap.cast(), tso);
            return;
        }
        if previous_info != ptr::addr_of!(stg_BLOCKING_QUEUE_CLEAN_info).cast_mut()
            && previous_info != ptr::addr_of!(stg_BLOCKING_QUEUE_DIRTY_info).cast_mut()
        {
            checkBlockingQueues(cap.cast(), tso);
            return;
        }
        if read_ptr(previous, BQ_OWNER) != tso {
            checkBlockingQueues(cap.cast(), tso);
        } else {
            wake_blocking_queue(cap.cast(), previous);
        }
    }
}
