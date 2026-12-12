use core::ffi::c_void;

type Closure = *mut c_void;
type Publish = unsafe extern "C" fn(Closure, Closure) -> Closure;
type UpdateOrigin = unsafe extern "C" fn(*mut Closure, Closure, Closure);

core::arch::global_asm!(".hidden ghc_rust_update_selector_chain");

/// Publish every indirection before updating the reference to the first selector.
///
/// # Safety
///
/// The marker supplies a chain of locked nonmoving selectors. The publish
/// callback saves the next link and releases the current selector. The origin
/// callback must use CAS because a mutator may have changed the reference.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_update_selector_chain(
    mut chain: Closure,
    origin: *mut Closure,
    first: Closure,
    value: Closure,
    publish: Publish,
    update_origin: UpdateOrigin,
) {
    while !chain.is_null() {
        chain = unsafe { publish(chain, value) };
    }
    if !origin.is_null() && first != value {
        unsafe { update_origin(origin, first, value) };
    }
}
