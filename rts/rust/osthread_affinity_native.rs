#![no_std]

unsafe extern "C" {
    fn ghc_rust_set_thread_affinity(capability: u32, count: u32);
}

/// Assign the calling OS thread to the CPUs for one capability.
#[unsafe(no_mangle)]
pub extern "C" fn setThreadAffinity(capability: u32, count: u32) {
    unsafe { ghc_rust_set_thread_affinity(capability, count) };
}
