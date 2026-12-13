#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("NONMOVING_SWEEP_MUT_LISTS_LAYOUT_RS"));

unsafe extern "C" {
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut oldest_gen: *mut u8;
    fn allocBlockOnNode_lock(node: u32) -> *mut u8;
    fn freeGroup(descriptor: *mut c_void);
    fn nonmovingIsAlive(closure: *mut u8) -> bool;
    fn recordMutableCap(closure: *const u8, cap: *mut u8, generation: u32);
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

// Note [Conservative nonmoving mutable list]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Keep every live mutable-list entry. This preserves younger-generation
// references without inspecting each closure's clean flag. Repeated entries
// increase later scan work but do not keep dead closures on the list.

/// Remove dead entries from each capability's oldest-generation mutable list.
///
/// # Safety
///
/// The collector stops mutators and owns all capability mutable lists.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_sweep_mut_lists() {
    unsafe {
        let generation = read::<u32>(oldest_gen, GEN_NO);
        for index in 0..n_capabilities as usize {
            let cap = AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Acquire);
            let lists = read::<*mut *mut u8>(cap, CAP_MUT_LISTS);
            let slot = lists.add(generation as usize);
            let old = slot.read();
            let fresh = allocBlockOnNode_lock(read::<u32>(cap, CAP_NODE));
            write(fresh, BDESC_LINK, ptr::null_mut::<u8>());
            write(fresh, BDESC_FREE, read::<*mut u8>(fresh, BDESC_START));
            slot.write(fresh);

            let mut descriptor = old;
            while !descriptor.is_null() {
                let next = read::<*mut u8>(descriptor, BDESC_LINK);
                let mut entry = read::<*mut *mut u8>(descriptor, BDESC_START);
                let end = read::<*mut *mut u8>(descriptor, BDESC_FREE);
                while entry < end {
                    let closure = entry.read();
                    if nonmovingIsAlive(closure) {
                        recordMutableCap(closure, cap, generation);
                    }
                    entry = entry.add(1);
                }
                freeGroup(descriptor.cast());
                descriptor = next;
            }
        }
    }
}
