use core::ffi::c_void;

core::arch::global_asm!(".hidden ghc_rust_new_spark");

/// Classify a spark after the pool owner attempts to enqueue it.
///
/// # Safety
///
/// The caller owns `pool`. The callbacks accept the supplied spark and pool.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_new_spark(
    pool: *mut c_void,
    spark: *mut c_void,
    fizzled: unsafe extern "C" fn(*mut c_void) -> bool,
    push: unsafe extern "C" fn(*mut c_void, *mut c_void) -> bool,
) -> u32 {
    if unsafe { fizzled(spark) } {
        2
    } else if unsafe { push(pool, spark) } {
        0
    } else {
        1
    }
}
