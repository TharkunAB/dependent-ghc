use core::ffi::c_int;
use core::mem::{offset_of, size_of};
use core::ptr::null_mut;

#[repr(C)]
struct ElfSectionHeader {
    name: u32,
    section_type: u32,
    flags: u64,
    address: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    alignment: u64,
    entry_size: u64,
}

const _: () = {
    assert!(size_of::<ElfSectionHeader>() == 64);
    assert!(offset_of!(ElfSectionHeader, section_type) == 4);
    assert!(offset_of!(ElfSectionHeader, flags) == 8);
    assert!(offset_of!(ElfSectionHeader, size) == 32);
    assert!(offset_of!(ElfSectionHeader, alignment) == 48);
};

core::arch::global_asm!(".hidden ghc_rust_elf_section_kind\n.hidden ghc_rust_elf_extras_sections");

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

/// Find the last symbol table and count aligned BSS bytes.
///
/// # Safety
///
/// `sections` must name `count` valid ELF section headers.
/// `symtab` and `bss_size` must point to writable outputs.
/// C checks the ELF section layout and constants in Elf.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_elf_extras_sections(
    sections: *mut ElfSectionHeader,
    count: u32,
    symtab: *mut *mut ElfSectionHeader,
    bss_size: *mut c_int,
) {
    let mut found = null_mut();
    let mut total = 0u64;
    unsafe {
        for index in 0..count as usize {
            let section = sections.add(index);
            if (*section).section_type == 2 {
                found = section;
            } else {
                let mut is_bss = 0;
                ghc_rust_elf_section_kind(
                    (*section).section_type,
                    (*section).flags,
                    &raw mut is_bss,
                );
                if is_bss != 0 && (*section).size > 0 {
                    let alignment = (*section).alignment;
                    let rounded = (*section).size.wrapping_add(alignment).wrapping_sub(1)
                        & !alignment.wrapping_sub(1);
                    total = total.wrapping_add(rounded);
                }
            }
        }
        *symtab = found;
        *bss_size = total as c_int;
    }
}
