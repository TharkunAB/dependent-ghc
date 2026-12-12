use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

unsafe extern "C" {
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushClosure(reg_cap: *mut c_void, old: *mut c_void);
    fn updateRemembSetPushClosure_(reg: *mut c_void, old: *mut c_void);
    static mut nonmoving_write_barrier_enabled: usize;
}

core::arch::global_asm!(".hidden ghc_rust_dirty_mut_var\n.hidden ghc_rust_dirty_tvar");

fn nonmoving_barrier_enabled() -> bool {
    unsafe {
        AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed) != 0
    }
}

/// Mark a MutVar dirty after its caller checks the clean tag.
///
/// # Safety
///
/// The caller must pass a valid register table, capability, MutVar, old
/// value, tag address, and offset. See Note [Rust mutable-variable barriers]
/// in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_dirty_mut_var(
    reg: *mut c_void,
    cap: *mut c_void,
    mvar: *mut u8,
    old: *mut c_void,
    info_offset: usize,
    dirty_info: *mut c_void,
    nonmoving_possible: c_int,
) {
    let info = unsafe { AtomicPtr::from_ptr(mvar.add(info_offset).cast()) };
    info.store(dirty_info, Ordering::Relaxed);
    unsafe { recordClosureMutated(cap, mvar.cast()) };
    if nonmoving_possible != 0 && nonmoving_barrier_enabled() {
        unsafe { updateRemembSetPushClosure_(reg, old) };
    }
}

/// Mark a TVar dirty if it has the clean tag.
///
/// # Safety
///
/// The caller must pass a valid capability, TVar, old value, tag addresses,
/// and offset. See Note [Rust mutable-variable barriers] in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_dirty_tvar(
    cap: *mut c_void,
    tvar: *mut u8,
    old: *mut c_void,
    info_offset: usize,
    clean_info: *mut c_void,
    dirty_info: *mut c_void,
    nonmoving_possible: c_int,
) {
    let info = unsafe { AtomicPtr::from_ptr(tvar.add(info_offset).cast()) };
    if info.load(Ordering::Relaxed) == clean_info {
        info.store(dirty_info, Ordering::Relaxed);
        unsafe { recordClosureMutated(cap, tvar.cast()) };
        if nonmoving_possible != 0 && nonmoving_barrier_enabled() {
            unsafe { updateRemembSetPushClosure(cap, old) };
        }
    }
}
