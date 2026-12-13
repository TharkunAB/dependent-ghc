#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicU32, Ordering};

include!(env!("GC_RESURRECT_LAYOUT_RS"));

unsafe extern "C" {
    static stg_END_TSO_QUEUE_closure: u8;
    static mut ghc_hs_iface: *mut u8;
    fn throwToSingleThreaded(cap: *mut u8, thread: *mut u8, exception: *mut u8);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
fn descriptor_for(pointer: *mut u8) -> *mut u8 {
    let address = pointer.addr();
    let descriptor = (address & !MBLOCK_MASK_VALUE)
        | ((address & MBLOCK_MASK_VALUE & !BLOCK_MASK_VALUE) >> BLOCK_TO_DESCR_SHIFT);
    ptr::with_exposed_provenance_mut(descriptor)
}

// Note [Resurrected threads]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~
// The collector has evacuated these threads. Put each one back on its
// generation list before delivering the exception for its blocked reason.
// All capabilities remain owned by the GC caller during this traversal.

/// Restore unreachable threads to generation lists and raise blocked exceptions.
///
/// # Safety
///
/// The caller owns all capabilities and the `threads` list ends at END_TSO_QUEUE.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn resurrectThreads(threads: *mut u8) {
    unsafe {
        let mut thread = threads;
        let end = ptr::addr_of!(stg_END_TSO_QUEUE_closure).cast_mut();
        while thread != end {
            let next = read::<*mut u8>(thread, TSO_GLOBAL_LINK);
            let generation: *mut u8 = read(descriptor_for(thread), BDESC_GEN);
            write(
                thread,
                TSO_GLOBAL_LINK,
                read::<*mut u8>(generation, GEN_THREADS),
            );
            write(generation, GEN_THREADS, thread);

            let cap = read::<*mut u8>(thread, TSO_CAP);
            let why = AtomicU32::from_ptr(thread.add(TSO_WHY_BLOCKED).cast())
                .load(Ordering::Relaxed) as usize
                & WHY_MASK_VALUE;
            let exception_offset = match why {
                BLOCKED_ON_MVAR_VALUE | BLOCKED_ON_MVAR_READ_VALUE => IFACE_BLOCKED_MVAR,
                BLOCKED_ON_BLACKHOLE_VALUE => IFACE_NON_TERMINATION,
                BLOCKED_ON_STM_VALUE => IFACE_BLOCKED_STM,
                NOT_BLOCKED_VALUE | BLOCKED_ON_MSG_THROWTO_VALUE => {
                    thread = next;
                    continue;
                }
                _ => barf(
                    c"native GC: invalid resurrected thread state %d".as_ptr(),
                    why as i32,
                ),
            };
            let exception = read::<*mut u8>(ghc_hs_iface, exception_offset);
            throwToSingleThreaded(cap, thread, exception);
            thread = next;
        }
    }
}
