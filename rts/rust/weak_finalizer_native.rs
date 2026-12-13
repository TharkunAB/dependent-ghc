#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;

include!(env!("WEAK_FINALIZER_LAYOUT_RS"));

unsafe extern "C" {
    static RtsFlags: u8;
    static mut ghc_hs_iface: *mut u8;
    fn ghc_rust_current_task() -> *mut u8;
    fn ghc_rust_run_c_finalizers(head: *mut u8, payload_offset: usize);
    fn ghc_rust_run_all_c_finalizers(
        list: *mut u8,
        running: *mut bool,
        callbacks_offset: usize,
        link_offset: usize,
        payload_offset: usize,
    );
    fn ghc_rust_schedule_finalizers(
        cap: *mut c_void,
        list: *mut u8,
        stack_size: u32,
        ccs: *mut c_void,
        link_offset: usize,
        array_payload_offset: usize,
        runner: unsafe extern "C" fn() -> *mut c_void,
        prepare_header: Option<unsafe extern "C" fn(*mut u8)>,
        trace_batch: Option<unsafe extern "C" fn(usize)>,
    );
    fn ghc_rust_run_some_finalizers(
        all: bool,
        callbacks_offset: usize,
        link_offset: usize,
        payload_offset: usize,
        running_flag: unsafe extern "C" fn() -> *mut bool,
        trace_begin: Option<unsafe extern "C" fn(usize)>,
        trace_end: Option<unsafe extern "C" fn(usize)>,
    ) -> bool;
}

unsafe extern "C" fn running_flag() -> *mut bool {
    unsafe {
        let task = ghc_rust_current_task();
        if task.is_null() {
            ptr::null_mut()
        } else {
            task.add(TASK_RUNNING_FINALIZERS).cast()
        }
    }
}

unsafe extern "C" fn finalizer_runner() -> *mut c_void {
    unsafe {
        ghc_hs_iface
            .add(IFACE_RUN_FINALIZERS)
            .cast::<*mut c_void>()
            .read()
    }
}

// Note [Weak finalizer ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The collector publishes dead weak pointers to the finalizer queue.
// An idle capability drains C callbacks under the queue lock. A Haskell
// batch runs on a new IO thread when any weak pointer has a finalizer.
// Read the current Task without creating one during shutdown.

/// Run every C callback in a finalizer chain.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn runCFinalizers(head: *mut u8) {
    unsafe { ghc_rust_run_c_finalizers(head, CFINALIZER_PAYLOAD) }
}

/// Run C callbacks for live weak objects during shutdown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn runAllCFinalizers(list: *mut u8) {
    unsafe {
        ghc_rust_run_all_c_finalizers(
            list,
            running_flag(),
            WEAK_CFINALIZERS,
            WEAK_LINK,
            CFINALIZER_PAYLOAD,
        )
    }
}

/// Publish dead weak pointers and schedule their Haskell finalizers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scheduleFinalizers(cap: *mut u8, list: *mut u8) {
    unsafe {
        let stack_size = ptr::addr_of!(RtsFlags)
            .add(FLAGS_INITIAL_STK_SIZE)
            .cast::<u32>()
            .read();
        ghc_rust_schedule_finalizers(
            cap.cast(),
            list,
            stack_size,
            ptr::null_mut(),
            WEAK_LINK,
            MUT_ARRAY_PAYLOAD,
            finalizer_runner,
            None,
            None,
        );
    }
}

/// Drain a bounded batch of C finalizers on an idle capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn runSomeFinalizers(all: bool) -> bool {
    unsafe {
        ghc_rust_run_some_finalizers(
            all,
            WEAK_CFINALIZERS,
            WEAK_LINK,
            CFINALIZER_PAYLOAD,
            running_flag,
            None,
            None,
        )
    }
}

/// Run pending C finalizers while the capability is idle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn doIdleGCWork(_cap: *mut u8, all: bool) -> bool {
    unsafe { runSomeFinalizers(all) }
}
