#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::c_void;

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

type RootVisitor = unsafe extern "C" fn(*mut c_void, *mut *mut u8);

unsafe extern "C" {
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    fn markCapabilityIOManager(visitor: RootVisitor, user: *mut c_void, manager: *mut u8);
    fn stmPreGCHook(cap: *mut c_void);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

/// Evacuate one root in the single GC worker.
///
/// # Safety
///
/// `user` must be the current GC thread. `slot` must be a live root slot.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mark_root(user: *mut c_void, slot: *mut *mut u8) {
    unsafe { ghc_rust_gc_evacuate_root(user.cast(), slot) }
}

/// Visit scheduler, foreign-call, and I/O roots on one capability.
///
/// # Safety
///
/// `cap` must be a live capability in the stopped world.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCapability(
    visitor: RootVisitor,
    user: *mut c_void,
    cap: *mut u8,
    _no_mark_sparks: bool,
) {
    unsafe {
        visitor(user, cap.add(CAP_RUN_HD).cast());
        visitor(user, cap.add(CAP_RUN_TL).cast());
        let mut incall = read::<*mut u8>(cap, CAP_SUSPENDED_CCALLS);
        while !incall.is_null() {
            visitor(user, incall.add(INCALL_SUSPENDED_TSO).cast());
            incall = read(incall, INCALL_NEXT);
        }
        markCapabilityIOManager(visitor, user, read(cap, CAP_IOMGR));
        stmPreGCHook(cap.cast());
    }
}

/// Visit every capability in the vanilla RTS.
///
/// # Safety
///
/// The caller must stop Haskell execution before visiting the roots.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCapabilities(visitor: RootVisitor, user: *mut c_void) {
    unsafe {
        for index in 0..n_capabilities as usize {
            let cap = capabilities.add(index).read();
            markCapability(visitor, user, cap, false);
        }
    }
}
