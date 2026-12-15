#![no_std]

use core::ffi::{c_int, c_void};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("STORAGE_BARRIERS_LAYOUT_RS"));

unsafe extern "C" {
    fn ghc_rust_dirty_mut_var(
        reg: *mut c_void,
        cap: *mut c_void,
        mvar: *mut u8,
        old: *mut c_void,
        info_offset: usize,
        dirty_info: *mut c_void,
        nonmoving_possible: c_int,
    );
    fn ghc_rust_dirty_tvar(
        cap: *mut c_void,
        tvar: *mut u8,
        old: *mut c_void,
        info_offset: usize,
        clean_info: *mut c_void,
        dirty_info: *mut c_void,
        nonmoving_possible: c_int,
    );
    fn ghc_rust_dirty_tso(
        cap: *mut c_void,
        tso: *mut u8,
        dirty_offset: usize,
        nonmoving_possible: c_int,
    );
    fn ghc_rust_dirty_stack(
        cap: *mut c_void,
        stack: *mut u8,
        dirty_offset: usize,
        nonmoving_possible: c_int,
    );
    fn ghc_rust_mvar_barrier(
        cap: *mut c_void,
        mvar: *mut u8,
        old: *mut c_void,
        head_offset: usize,
        tail_offset: usize,
        nonmoving_possible: c_int,
        record_mutation: c_int,
    );
    fn recordClosureMutated(cap: *mut c_void, closure: *mut c_void);
    fn updateRemembSetPushClosure(cap: *mut c_void, old: *mut c_void);

    static stg_MUT_VAR_DIRTY_info: u8;
    static stg_TVAR_CLEAN_info: u8;
    static stg_TVAR_DIRTY_info: u8;
}

#[unsafe(no_mangle)]
pub static mut dyn_caf_list: *mut c_void = null_mut();
#[unsafe(no_mangle)]
pub static mut debug_caf_list: *mut c_void = null_mut();
#[unsafe(no_mangle)]
pub static mut revertible_caf_list: *mut c_void = null_mut();
#[unsafe(no_mangle)]
pub static mut nonmoving_write_barrier_enabled: usize = 0;

#[inline]
unsafe fn capability_from_reg(reg: *mut c_void) -> *mut c_void {
    reg.cast::<u8>().wrapping_sub(CAP_REG_OFFSET).cast()
}

#[inline]
fn nonmoving_barrier_enabled() -> bool {
    cfg!(ghc_rts_threaded)
        && unsafe {
            AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled).load(Ordering::Relaxed)
                != 0
        }
}

// Note [Storage write barriers]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// These entries use the C layout of the selected RTS way. The C probe checks
// each field width and gives Rust its offset. A TSO link update records the
// mutation and pushes the old pointer before it stores the new pointer.

/// Mark a MutVar dirty after its caller checks the clean info table.
///
/// # Safety
///
/// `reg`, `mvar`, and `old` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dirty_MUT_VAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void) {
    let cap = unsafe { capability_from_reg(reg) };
    unsafe {
        ghc_rust_dirty_mut_var(
            reg,
            cap,
            mvar,
            old,
            0,
            &raw const stg_MUT_VAR_DIRTY_info as *mut c_void,
            cfg!(ghc_rts_threaded) as c_int,
        )
    };
}

/// Mark a TVar dirty if it has the clean info table.
///
/// # Safety
///
/// `cap`, `tvar`, and `old` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dirty_TVAR(cap: *mut c_void, tvar: *mut u8, old: *mut c_void) {
    unsafe {
        ghc_rust_dirty_tvar(
            cap,
            tvar,
            old,
            0,
            &raw const stg_TVAR_CLEAN_info as *mut c_void,
            &raw const stg_TVAR_DIRTY_info as *mut c_void,
            cfg!(ghc_rts_threaded) as c_int,
        )
    };
}

#[inline]
unsafe fn set_tso_field(cap: *mut c_void, tso: *mut u8, target: *mut c_void, field_offset: usize) {
    let dirty = unsafe { AtomicU32::from_ptr(tso.add(TSO_DIRTY).cast()) };
    if dirty.load(Ordering::Relaxed) == 0 {
        dirty.store(1, Ordering::Relaxed);
        unsafe { recordClosureMutated(cap, tso.cast()) };
        if nonmoving_barrier_enabled() {
            let old = unsafe { tso.add(field_offset).cast::<*mut c_void>().read() };
            unsafe { updateRemembSetPushClosure(cap, old) };
        }
    }
    unsafe { AtomicPtr::from_ptr(tso.add(field_offset).cast()).store(target, Ordering::Relaxed) };
}

/// Set a TSO link and record the old link if the TSO was clean.
///
/// # Safety
///
/// `cap` and `tso` must be valid. The caller must own the TSO link field.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setTSOLink(cap: *mut c_void, tso: *mut u8, target: *mut c_void) {
    unsafe { set_tso_field(cap, tso, target, TSO_LINK) };
}

/// Set a TSO previous link and record the old link if the TSO was clean.
///
/// # Safety
///
/// `cap` and `tso` must be valid. The caller must own the TSO previous field.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn setTSOPrev(cap: *mut c_void, tso: *mut u8, target: *mut c_void) {
    unsafe { set_tso_field(cap, tso, target, TSO_PREV) };
}

/// Record a TSO mutation and the TSO for nonmoving collection.
///
/// # Safety
///
/// `cap` and `tso` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dirty_TSO(cap: *mut c_void, tso: *mut u8) {
    unsafe { ghc_rust_dirty_tso(cap, tso, TSO_DIRTY, cfg!(ghc_rts_threaded) as c_int) };
}

/// Record a stack before it becomes dirty.
///
/// # Safety
///
/// `cap` and `stack` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dirty_STACK(cap: *mut c_void, stack: *mut u8) {
    unsafe { ghc_rust_dirty_stack(cap, stack, STACK_DIRTY, cfg!(ghc_rts_threaded) as c_int) };
}

/// Record the previous MVar fields before mutation.
///
/// # Safety
///
/// `reg`, `mvar`, and `old` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn update_MVAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void) {
    let cap = unsafe { capability_from_reg(reg) };
    unsafe {
        ghc_rust_mvar_barrier(
            cap,
            mvar,
            old,
            MVAR_HEAD,
            MVAR_TAIL,
            cfg!(ghc_rts_threaded) as c_int,
            0,
        )
    };
}

/// Record the previous MVar fields and add the MVar to the mutable list.
///
/// # Safety
///
/// `reg`, `mvar`, and `old` must satisfy the Storage.c write-barrier contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dirty_MVAR(reg: *mut c_void, mvar: *mut u8, old: *mut c_void) {
    let cap = unsafe { capability_from_reg(reg) };
    unsafe {
        ghc_rust_mvar_barrier(
            cap,
            mvar,
            old,
            MVAR_HEAD,
            MVAR_TAIL,
            cfg!(ghc_rts_threaded) as c_int,
            1,
        )
    };
}
