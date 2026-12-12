use core::ffi::c_int;

core::arch::global_asm!(".hidden ghc_rust_elf_section_kind");

/// Classify an ELF section for RTS code and data handling.
///
/// # Safety
///
/// `is_bss` must point to a writable C `int`. C checks the numeric ELF
/// and section-kind constants. See Note [ELF section classification] in Elf.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_elf_section_kind(
    section_type: u32,
    flags: u64,
    is_bss: *mut c_int,
) -> c_int {
    unsafe { is_bss.write(0) };
    let allocated = flags & 2 != 0;
    let writable = flags & 1 != 0;
    let executable = flags & 4 != 0;
    match section_type {
        1 if allocated => {
            if executable || !writable {
                0
            } else {
                1
            }
        }
        14 if allocated && writable => 2,
        15 if allocated && writable => 3,
        8 if allocated && writable => {
            unsafe { is_bss.write(1) };
            1
        }
        _ => 4,
    }
}
