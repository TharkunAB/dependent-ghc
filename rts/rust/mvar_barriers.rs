use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicUsize, Ordering};

unsafe extern "C" {
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushClosure(cap: *mut c_void, old: *mut c_void);
    static mut nonmoving_write_barrier_enabled: usize;
}

core::arch::global_asm!(".hidden ghc_rust_mvar_barrier");

/// Record the MVar fields before mutation, then record the MVar if requested.
///
/// # Safety
///
/// The caller must hold the MVar lock and pass a valid capability, MVar,
/// old value, and field offsets. See Note [Rust mutable-variable barriers]
/// in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_mvar_barrier(
    cap: *mut c_void,
    mvar: *mut u8,
    old: *mut c_void,
    head_offset: usize,
    tail_offset: usize,
    nonmoving_possible: c_int,
    record_mutation: c_int,
) {
    if nonmoving_possible != 0
        && unsafe {
            AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed)
                != 0
        }
    {
        unsafe { updateRemembSetPushClosure(cap, old) };
        let head = unsafe { mvar.add(head_offset).cast::<*mut c_void>().read() };
        unsafe { updateRemembSetPushClosure(cap, head) };
        let tail = unsafe { mvar.add(tail_offset).cast::<*mut c_void>().read() };
        unsafe { updateRemembSetPushClosure(cap, tail) };
    }
    if record_mutation != 0 {
        unsafe { recordClosureMutated(cap, mvar.cast()) };
    }
}
