use core::ffi::c_int;

core::arch::global_asm!(".hidden ghc_rust_memory_access_to_prot");

#[unsafe(no_mangle)]
extern "C" fn ghc_rust_memory_access_to_prot(
    access: c_int,
    prot_read: c_int,
    prot_write: c_int,
    prot_exec: c_int,
) -> c_int {
    match access {
        0 => 0,
        1 => prot_read,
        2 | 3 => prot_read | prot_write,
        4 => prot_read | prot_exec,
        5 => prot_read | prot_write | prot_exec,
        _ => -1,
    }
}
