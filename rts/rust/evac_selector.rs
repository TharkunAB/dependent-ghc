use core::ffi::c_void;
use core::sync::atomic::{AtomicPtr, Ordering};

core::arch::global_asm!(".hidden ghc_rust_unchain_thunk_selectors");

/*
Note [Evac selector chain]
~~~~~~~~~~~~~~~~~~~~~~~~~~
C links selector thunks through the word after StgHeader. Read the next link
before writing the indirectee. A release store of the info pointer publishes
the new payload. The C caller checks the native closure layout.
*/

/// Replace a chain of locked selector thunks with indirections.
///
/// # Safety
///
/// The caller owns the locked chain. Each link points to a valid selector or
/// is null. The value and both info pointers stay valid during this call.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_unchain_thunk_selectors(
    mut chain: *mut c_void,
    value: *mut c_void,
    ind_info: *mut c_void,
    selector_info: *mut c_void,
) {
    while !chain.is_null() {
        unsafe {
            let link = AtomicPtr::<c_void>::from_ptr(chain.cast::<u8>().add(8).cast());
            let next = link.load(Ordering::Relaxed);
            let info = AtomicPtr::<c_void>::from_ptr(chain.cast());
            if chain == value {
                let selectee = AtomicPtr::<c_void>::from_ptr(chain.cast::<u8>().add(16).cast());
                selectee.store(value, Ordering::Relaxed);
                info.store(selector_info, Ordering::Release);
            } else {
                link.store(value, Ordering::Relaxed);
                info.store(ind_info, Ordering::Release);
            }
            chain = next;
        }
    }
}
