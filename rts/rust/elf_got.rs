use core::ffi::{c_int, c_void};
use core::mem::{offset_of, size_of};

#[repr(C)]
struct ElfShdr {
    sh_name: u32,
    sh_type: u32,
    sh_flags: u64,
    sh_addr: u64,
    sh_offset: u64,
    sh_size: u64,
    sh_link: u32,
    sh_info: u32,
    sh_addralign: u64,
    sh_entsize: u64,
}

#[repr(C)]
struct ElfSym {
    st_name: u32,
    st_info: u8,
    st_other: u8,
    st_shndx: u16,
    st_value: u64,
    st_size: u64,
}

#[repr(C)]
struct ElfSymbol {
    name: *mut c_void,
    addr: *mut c_void,
    got_addr: *mut c_void,
    elf_sym: *const ElfSym,
}

#[repr(C)]
struct ElfSymbolTable {
    index: u32,
    symbols: *mut ElfSymbol,
    n_symbols: usize,
    names: *mut u8,
    next: *mut ElfSymbolTable,
}

const _: () = {
    assert!(size_of::<ElfShdr>() == 64);
    assert!(offset_of!(ElfShdr, sh_type) == 4);
    assert!(offset_of!(ElfShdr, sh_offset) == 24);
    assert!(offset_of!(ElfShdr, sh_size) == 32);
    assert!(size_of::<ElfSym>() == 24);
    assert!(offset_of!(ElfSym, st_info) == 4);
    assert!(size_of::<ElfSymbol>() == 32);
    assert!(offset_of!(ElfSymbol, got_addr) == 16);
    assert!(offset_of!(ElfSymbol, elf_sym) == 24);
    assert!(size_of::<ElfSymbolTable>() == 40);
    assert!(offset_of!(ElfSymbolTable, symbols) == 8);
    assert!(offset_of!(ElfSymbolTable, n_symbols) == 16);
    assert!(offset_of!(ElfSymbolTable, next) == 32);
};

core::arch::global_asm!(".hidden ghc_rust_need_got_slot");
core::arch::global_asm!(".hidden ghc_rust_count_got_slots");
core::arch::global_asm!(".hidden ghc_rust_assign_got_slots");
core::arch::global_asm!(".hidden ghc_rust_fill_got");
core::arch::global_asm!(".hidden ghc_rust_verify_got");
core::arch::global_asm!(".hidden ghc_rust_free_got");

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_need_got_slot(info: u8) -> bool {
    let binding = info >> 4;
    let symbol_type = info & 0x0f;
    binding == 1 || binding == 2 || symbol_type == 3
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_count_got_slots(
    sections: *const ElfShdr,
    n_sections: c_int,
    image: *const u8,
) -> usize {
    let mut slots = 0usize;
    for i in 0..n_sections.max(0) as usize {
        let section = unsafe { &*sections.add(i) };
        if section.sh_type != 2 {
            continue;
        }
        let symbols = unsafe { image.add(section.sh_offset as usize).cast::<ElfSym>() };
        let n_symbols = section.sh_size as usize / size_of::<ElfSym>();
        for j in 0..n_symbols {
            let info = unsafe { (*symbols.add(j)).st_info };
            if unsafe { ghc_rust_need_got_slot(info) } {
                slots = slots.wrapping_add(1);
            }
        }
    }
    slots
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_assign_got_slots(
    mut tables: *mut ElfSymbolTable,
    got_start: *mut c_void,
) {
    let mut slot = 0usize;
    while !tables.is_null() {
        let table = unsafe { &mut *tables };
        for i in 0..table.n_symbols {
            let symbol = unsafe { &mut *table.symbols.add(i) };
            let info = unsafe { (*symbol.elf_sym).st_info };
            if unsafe { ghc_rust_need_got_slot(info) } {
                symbol.got_addr = got_start
                    .cast::<u8>()
                    .wrapping_add(slot.wrapping_mul(size_of::<usize>()))
                    .cast();
                slot = slot.wrapping_add(1);
            }
        }
        tables = table.next;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_fill_got(
    mut tables: *mut ElfSymbolTable,
    object: *mut c_void,
    resolve: unsafe extern "C" fn(*mut c_void, *mut ElfSymbol) -> bool,
) -> bool {
    while !tables.is_null() {
        let table = unsafe { &mut *tables };
        for i in 0..table.n_symbols {
            let symbol = unsafe { &mut *table.symbols.add(i) };
            let info = unsafe { (*symbol.elf_sym).st_info };
            if unsafe { ghc_rust_need_got_slot(info) } {
                if unsafe { resolve(object, symbol) } {
                    return true;
                }
                unsafe { symbol.got_addr.cast::<*mut c_void>().write(symbol.addr) };
            }
        }
        tables = table.next;
    }
    false
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_verify_got(mut tables: *mut ElfSymbolTable) -> c_int {
    while !tables.is_null() {
        let table = unsafe { &*tables };
        for i in 0..table.n_symbols {
            let symbol = unsafe { &*table.symbols.add(i) };
            if !symbol.got_addr.is_null()
                && unsafe { symbol.got_addr.cast::<*mut c_void>().read() } != symbol.addr
            {
                return 1;
            }
            if symbol.addr.addr() & 0xffff_0000_0000_0000 != 0 {
                return 2;
            }
        }
        tables = table.next;
    }
    0
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_free_got(start: *mut *mut c_void, size: *mut usize) {
    unsafe {
        start.write(core::ptr::null_mut());
        size.write(0);
    }
}
