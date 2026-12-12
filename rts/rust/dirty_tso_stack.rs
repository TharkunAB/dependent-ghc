use core::ffi::{c_int, c_void};
use core::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering};

unsafe extern "C" {
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushTSO(cap: *mut c_void, tso: *mut c_void);
    fn updateRemembSetPushStack(cap: *mut c_void, stack: *mut c_void);
    static mut nonmoving_write_barrier_enabled: usize;
}

core::arch::global_asm!(".hidden ghc_rust_dirty_tso\n.hidden ghc_rust_dirty_stack");

fn nonmoving_barrier_enabled() -> bool {
    unsafe {
        AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed) != 0
    }
}

/// Record a TSO mutation and then check the nonmoving write barrier.
///
/// # Safety
///
/// The caller must own `cap` and pass a valid TSO and dirty-field offset.
/// See Note [Rust TSO and stack dirtying] in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_dirty_tso(
    cap: *mut c_void,
    tso: *mut u8,
    dirty_offset: usize,
    nonmoving_possible: c_int,
) {
    let dirty = unsafe { AtomicU32::from_ptr(tso.add(dirty_offset).cast()) };
    if dirty.load(Ordering::Relaxed) == 0 {
        dirty.store(1, Ordering::Relaxed);
        unsafe { recordClosureMutated(cap, tso.cast()) };
    }
    if nonmoving_possible != 0 && nonmoving_barrier_enabled() {
        unsafe { updateRemembSetPushTSO(cap, tso.cast()) };
    }
}

/// Check the nonmoving write barrier before changing a stack's dirty flag.
///
/// # Safety
///
/// The caller must own `cap` and pass a valid stack and dirty-field offset.
/// See Note [Rust TSO and stack dirtying] in Storage.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_dirty_stack(
    cap: *mut c_void,
    stack: *mut u8,
    dirty_offset: usize,
    nonmoving_possible: c_int,
) {
    if nonmoving_possible != 0 && nonmoving_barrier_enabled() {
        unsafe { updateRemembSetPushStack(cap, stack.cast()) };
    }
    let dirty = unsafe { AtomicU8::from_ptr(stack.add(dirty_offset).cast()) };
    if dirty.load(Ordering::Relaxed) == 0 {
        dirty.store(1, Ordering::Relaxed);
        unsafe { recordClosureMutated(cap, stack.cast()) };
    }
}
