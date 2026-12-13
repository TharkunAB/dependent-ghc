use core::ffi::c_int;

unsafe extern "C" {
    fn exit(code: c_int) -> !;
}

core::arch::global_asm!(".hidden ghc_rust_stg_exit");

#[unsafe(no_mangle)]
static mut exitFn: Option<unsafe extern "C" fn(c_int)> = None;

#[unsafe(no_mangle)]
unsafe extern "C" fn stg_exit(code: c_int) -> ! {
    unsafe {
        if let Some(hook) = exitFn {
            hook(code);
        }
        exit(code)
    }
}

/// Terminate the process after the exit hook runs.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_stg_exit(code: c_int) -> ! {
    unsafe { stg_exit(code) }
}
