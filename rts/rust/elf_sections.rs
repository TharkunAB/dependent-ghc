core::arch::global_asm!(".hidden ghc_rust_elf_shnum\n.hidden ghc_rust_elf_shstrndx");

/// Select the section count from the ELF header or section zero.
///
/// # Safety
///
/// `section_zero` must point to a valid section header when `count` is zero.
/// `size_offset` must name its 64-bit size field. See Note [Many ELF Sections]
/// in Elf.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_elf_shnum(
    count: u16,
    section_zero: *const u8,
    size_offset: usize,
) -> u32 {
    if count != 0 {
        count as u32
    } else {
        unsafe { section_zero.add(size_offset).cast::<u64>().read_unaligned() as u32 }
    }
}

/// Select the section-name table index from the ELF header or section zero.
///
/// # Safety
///
/// `section_zero` must point to a valid section header when `index` equals
/// `extended`. `link_offset` must name its 32-bit link field.
/// See Note [Many ELF Sections] in Elf.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_elf_shstrndx(
    index: u16,
    extended: u16,
    section_zero: *const u8,
    link_offset: usize,
) -> u32 {
    if index != extended {
        index as u32
    } else {
        unsafe { section_zero.add(link_offset).cast::<u32>().read_unaligned() }
    }
}
