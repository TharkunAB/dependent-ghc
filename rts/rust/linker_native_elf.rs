#![no_std]

use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::{size_of, transmute};
use core::ptr::{self, null_mut};

include!(env!("LINKER_NATIVE_ELF_LAYOUT_RS"));

#[repr(C)]
#[derive(Clone, Copy)]
struct ElfHeader {
    ident: [u8; 16],
    object_type: u16,
    machine: u16,
    version: u32,
    entry: u64,
    program_offset: u64,
    section_offset: u64,
    flags: u32,
    header_size: u16,
    program_entry_size: u16,
    program_count: u16,
    section_entry_size: u16,
    section_count: u16,
    section_name_index: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SectionHeader {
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

#[repr(C)]
#[derive(Clone, Copy)]
struct ElfSymbol {
    name: u32,
    info: u8,
    other: u8,
    section: u16,
    value: u64,
    size: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ElfRela {
    offset: u64,
    info: u64,
    addend: i64,
}

const _: () = {
    assert!(size_of::<ElfHeader>() == ELF_EHDR_BYTES);
    assert!(size_of::<SectionHeader>() == ELF_SHDR_BYTES);
    assert!(size_of::<ElfSymbol>() == ELF_SYM_BYTES);
    assert!(size_of::<ElfRela>() == ELF_RELA_BYTES);
    assert!(PTHREAD_MUTEX_BYTES == size_of::<Mutex>());
    assert!(PTHREAD_MUTEX_ALIGNMENT == align_of::<Mutex>());
    assert!(PTHREAD_ONCE_BYTES == size_of::<c_int>());
};

#[repr(C, align(8))]
struct Mutex([u8; 40]);

#[repr(C)]
struct Section {
    address: *mut u8,
    size: usize,
    mapped_size: usize,
    flags: u64,
    section_type: u32,
}

#[repr(C)]
struct Symbol {
    name: *const c_char,
    address: usize,
    binding: u8,
    kind: u8,
    section: u16,
}

#[repr(C)]
struct ExtraPage {
    address: *mut u8,
    used: usize,
    executable: bool,
    next: *mut ExtraPage,
}

#[repr(C)]
struct Object {
    path: *mut c_char,
    image: *mut u8,
    image_size: usize,
    sections: *mut Section,
    section_count: usize,
    symbols: *mut Symbol,
    symbol_count: usize,
    symbol_table: usize,
    extras: *mut ExtraPage,
    foreign_exports: *mut ForeignExportsList,
    resolved: bool,
    active: bool,
    purged: bool,
    marked: bool,
    dependencies: *mut Dependency,
    next: *mut Object,
}

#[repr(C)]
struct Dependency {
    object: *mut Object,
    next: *mut Dependency,
}

#[repr(C)]
struct ForeignExportsList {
    next: *mut ForeignExportsList,
    n_entries: c_int,
    oc: *mut c_void,
    stable_ptrs: *mut *mut c_void,
}

#[repr(C)]
struct ArchiveSymbol {
    name: *const c_char,
    member_offset: usize,
    loaded: bool,
}

#[repr(C)]
struct Archive {
    path: *mut c_char,
    image: *mut u8,
    image_size: usize,
    symbols: *mut ArchiveSymbol,
    symbol_count: usize,
    active: bool,
    purged: bool,
    next: *mut Archive,
}

static mut OBJECTS: *mut Object = null_mut();
static mut ARCHIVES: *mut Archive = null_mut();
static mut ELF_MUTEX: Mutex = Mutex([0; 40]);
static mut ELF_ONCE: c_int = 0;
static mut UNLOAD_READY: bool = false;
static mut UNLOAD_PREPARED: bool = false;

#[unsafe(no_mangle)]
pub static mut object_code_mark_bit: u8 = 0;
#[unsafe(no_mangle)]
pub static mut n_unloaded_objects: c_int = 0;

unsafe extern "C" {
    static RtsFlags: u8;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn fseek(file: *mut c_void, offset: c_long, origin: c_int) -> c_int;
    fn ftell(file: *mut c_void) -> c_long;
    fn fread(buffer: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
    fn mmap(
        address: *mut c_void,
        size: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        offset: isize,
    ) -> *mut c_void;
    fn munmap(address: *mut c_void, size: usize) -> c_int;
    fn mprotect(address: *mut c_void, size: usize, prot: c_int) -> c_int;
    fn strlen(text: *const c_char) -> usize;
    fn strcmp(left: *const c_char, right: *const c_char) -> c_int;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgCallocBytes(count: usize, size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn errorBelch(format: *const c_char, ...);
    fn ghc_rust_lookup_dynamic_symbol(name: *const c_char) -> *mut c_void;
    fn ghc_rust_foreign_exports_begin_loading(object: *mut c_void);
    fn ghc_rust_foreign_exports_finish_loading(
        check: Option<unsafe extern "C" fn(*mut ForeignExportsList)>,
        head: unsafe extern "C" fn(*mut c_void) -> *mut *mut ForeignExportsList,
    );
    fn freeStablePtr(pointer: *mut c_void);
    fn pthread_once(once: *mut c_int, init: extern "C" fn()) -> c_int;
    fn pthread_mutex_init(mutex: *mut Mutex, attr: *const c_void) -> c_int;
    fn pthread_mutex_lock(mutex: *mut Mutex) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut Mutex) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
}

extern "C" fn init_elf_mutex() {
    if unsafe { pthread_mutex_init(&raw mut ELF_MUTEX, ptr::null()) } != 0 {
        unsafe { barf(c"ELF linker mutex initialization failed".as_ptr()) };
    }
}

// Note [Native linker lock order]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// ELF operations hold ELF_MUTEX. Symbol resolution can then take the DSO
// mutex. DSO operations never take ELF_MUTEX while holding their mutex.
unsafe fn lock() {
    unsafe {
        if pthread_once(&raw mut ELF_ONCE, init_elf_mutex) != 0
            || pthread_mutex_lock(&raw mut ELF_MUTEX) != 0
        {
            barf(c"ELF linker lock failed".as_ptr());
        }
    }
}

unsafe fn unlock() {
    if unsafe { pthread_mutex_unlock(&raw mut ELF_MUTEX) } != 0 {
        unsafe { barf(c"ELF linker unlock failed".as_ptr()) };
    }
}

unsafe extern "C" fn foreign_exports_head(object: *mut c_void) -> *mut *mut ForeignExportsList {
    unsafe { &raw mut (*object.cast::<Object>()).foreign_exports }
}

unsafe extern "C" fn check_foreign_exports(exports: *mut ForeignExportsList) {
    if unsafe { !(*exports).stable_ptrs.is_null() } {
        unsafe { barf(c"ELF foreign exports already own stable pointers".as_ptr()) };
    }
}

unsafe fn free_foreign_exports(object: *mut Object) {
    unsafe {
        let mut exports = (*object).foreign_exports;
        while !exports.is_null() {
            let next = (*exports).next;
            for index in 0..(*exports).n_entries as usize {
                freeStablePtr((*exports).stable_ptrs.add(index).read());
            }
            stgFree((*exports).stable_ptrs.cast());
            (*exports).stable_ptrs = null_mut();
            (*exports).next = null_mut();
            exports = next;
        }
        (*object).foreign_exports = null_mut();
    }
}

unsafe fn bad(path: *const c_char, message: *const c_char) -> bool {
    unsafe { errorBelch(c"%s: %s".as_ptr(), path, message) };
    false
}

fn within(total: usize, offset: u64, length: u64) -> bool {
    usize::try_from(offset)
        .ok()
        .and_then(|start| {
            usize::try_from(length)
                .ok()
                .and_then(|len| start.checked_add(len))
        })
        .is_some_and(|end| end <= total)
}

unsafe fn get<T: Copy>(image: *const u8, total: usize, offset: u64) -> Option<T> {
    if !within(total, offset, size_of::<T>() as u64) {
        return None;
    }
    Some(unsafe { image.add(offset as usize).cast::<T>().read_unaligned() })
}

unsafe fn section_header(object: *const Object, index: usize) -> Option<SectionHeader> {
    unsafe {
        if index >= (*object).section_count {
            return None;
        }
        let header = get::<ElfHeader>((*object).image, (*object).image_size, 0)?;
        let offset = header
            .section_offset
            .checked_add((index as u64).checked_mul(ELF_SHDR_BYTES as u64)?)?;
        get((*object).image, (*object).image_size, offset)
    }
}

unsafe fn alloc_page() -> *mut u8 {
    let result = unsafe {
        mmap(
            null_mut(),
            4096,
            (PROT_READ_VALUE | PROT_WRITE_VALUE) as c_int,
            (MAP_PRIVATE_VALUE | MAP_ANONYMOUS_VALUE | MAP_32BIT_VALUE) as c_int,
            -1,
            0,
        )
    };
    if result.addr() == usize::MAX {
        null_mut()
    } else {
        result.cast()
    }
}

unsafe fn map_section(size: usize) -> (*mut u8, usize) {
    let Some(mapped_size) = size.checked_add(4095).map(|size| size & !4095) else {
        return (null_mut(), 0);
    };
    if mapped_size == 0 {
        return (null_mut(), 0);
    }
    let result = unsafe {
        mmap(
            null_mut(),
            mapped_size,
            (PROT_READ_VALUE | PROT_WRITE_VALUE) as c_int,
            (MAP_PRIVATE_VALUE | MAP_ANONYMOUS_VALUE | MAP_32BIT_VALUE) as c_int,
            -1,
            0,
        )
    };
    if result.addr() == usize::MAX {
        (null_mut(), 0)
    } else {
        (result.cast(), mapped_size)
    }
}

unsafe fn extra_slot(object: *mut Object, executable: bool, bytes: usize) -> *mut u8 {
    unsafe {
        let mut page = (*object).extras;
        while !page.is_null() {
            if (*page).executable == executable && (*page).used + bytes <= 4096 {
                break;
            }
            page = (*page).next;
        }
        if page.is_null() {
            let address = alloc_page();
            if address.is_null() {
                return null_mut();
            }
            page = stgMallocBytes(size_of::<ExtraPage>(), c"ELF extra page".as_ptr()).cast();
            page.write(ExtraPage {
                address,
                used: 0,
                executable,
                next: (*object).extras,
            });
            (*object).extras = page;
        }
        let slot = (*page).address.add((*page).used);
        (*page).used += bytes;
        slot
    }
}

unsafe fn symbol_name(
    image: *const u8,
    total: usize,
    strings: SectionHeader,
    offset: u32,
) -> Option<*const c_char> {
    if offset as u64 >= strings.size || !within(total, strings.offset, strings.size) {
        return None;
    }
    let start = unsafe { image.add(strings.offset as usize + offset as usize) };
    let end = unsafe { image.add((strings.offset + strings.size) as usize) };
    let mut current = start;
    while current < end {
        if unsafe { current.read() } == 0 {
            return Some(start.cast());
        }
        current = unsafe { current.add(1) };
    }
    None
}

unsafe fn find_loaded(path: *const c_char) -> *mut Object {
    unsafe {
        let mut object = OBJECTS;
        while !object.is_null() {
            if (*object).active && strcmp((*object).path, path) == 0 {
                return object;
            }
            object = (*object).next;
        }
        null_mut()
    }
}

unsafe fn find_archive(path: *const c_char) -> *mut Archive {
    unsafe {
        let mut archive = ARCHIVES;
        while !archive.is_null() {
            if (*archive).active && strcmp((*archive).path, path) == 0 {
                return archive;
            }
            archive = (*archive).next;
        }
        null_mut()
    }
}

fn decimal(bytes: &[u8]) -> Option<usize> {
    let mut value = 0_usize;
    let mut seen = false;
    for byte in bytes {
        if *byte == b' ' {
            break;
        }
        if !byte.is_ascii_digit() {
            return None;
        }
        seen = true;
        value = value.checked_mul(10)?.checked_add((byte - b'0') as usize)?;
    }
    seen.then_some(value)
}

unsafe fn archive_member(archive: *mut Archive, offset: usize) -> Option<(*const u8, usize)> {
    unsafe {
        let end = offset.checked_add(60)?;
        if end > (*archive).image_size {
            return None;
        }
        let header = core::slice::from_raw_parts((*archive).image.add(offset), 60);
        if &header[58..60] != b"`\n" {
            return None;
        }
        let size = decimal(&header[48..58])?;
        if end.checked_add(size)? > (*archive).image_size {
            return None;
        }
        Some(((*archive).image.add(end), size))
    }
}

unsafe fn load_archive_member(archive: *mut Archive, offset: usize) -> bool {
    unsafe {
        let Some((source, size)) = archive_member(archive, offset) else {
            return bad((*archive).path, c"invalid GNU archive member".as_ptr());
        };
        if size < ELF_EHDR_BYTES || core::slice::from_raw_parts(source, 4) != b"\x7fELF" {
            return bad(
                (*archive).path,
                c"GNU archive member is not an ELF object".as_ptr(),
            );
        }
        let image = stgMallocBytes(size, c"ELF archive member".as_ptr()).cast::<u8>();
        ptr::copy_nonoverlapping(source, image, size);
        if !load_image((*archive).path, image, size) {
            return false;
        }
        for index in 0..(*archive).symbol_count {
            let symbol = &mut *(*archive).symbols.add(index);
            if symbol.member_offset == offset {
                symbol.loaded = true;
            }
        }
        true
    }
}

unsafe fn find_archive_symbol(name: *const c_char) -> bool {
    unsafe {
        let mut archive = ARCHIVES;
        while !archive.is_null() {
            if (*archive).active {
                for index in 0..(*archive).symbol_count {
                    let symbol = &*(*archive).symbols.add(index);
                    if !symbol.loaded && strcmp(symbol.name, name) == 0 {
                        return load_archive_member(archive, symbol.member_offset);
                    }
                }
            }
            archive = (*archive).next;
        }
        false
    }
}

unsafe fn find_symbol(name: *const c_char) -> usize {
    unsafe {
        let mut weak = 0;
        let mut object = OBJECTS;
        while !object.is_null() {
            if (*object).active {
                for index in 0..(*object).symbol_count {
                    let symbol = &*(*object).symbols.add(index);
                    if symbol.section != 0
                        && (symbol.binding == STB_GLOBAL_VALUE as u8
                            || symbol.binding == STB_WEAK_VALUE as u8)
                        && strcmp(symbol.name, name) == 0
                    {
                        if symbol.binding == STB_GLOBAL_VALUE as u8 {
                            return symbol.address;
                        }
                        weak = symbol.address;
                    }
                }
            }
            object = (*object).next;
        }
        if weak != 0 {
            weak
        } else {
            if find_archive_symbol(name) {
                return find_symbol(name);
            }
            ghc_rust_lookup_dynamic_symbol(name).addr()
        }
    }
}

unsafe fn object_containing(address: usize) -> *mut Object {
    unsafe {
        let mut object = OBJECTS;
        while !object.is_null() {
            for index in 0..(*object).section_count {
                let section = &*(*object).sections.add(index);
                let start = section.address.addr();
                if start != 0 && address >= start && address - start < section.size {
                    return object;
                }
            }
            let mut page = (*object).extras;
            while !page.is_null() {
                let start = (*page).address.addr();
                if address >= start && address - start < 4096 {
                    return object;
                }
                page = (*page).next;
            }
            object = (*object).next;
        }
        null_mut()
    }
}

unsafe fn add_dependency(object: *mut Object, target_address: usize) {
    unsafe {
        let target = object_containing(target_address);
        if target.is_null() || target == object {
            return;
        }
        let mut dependency = (*object).dependencies;
        while !dependency.is_null() {
            if (*dependency).object == target {
                return;
            }
            dependency = (*dependency).next;
        }
        let dependency = stgMallocBytes(size_of::<Dependency>(), c"ELF dependency".as_ptr())
            .cast::<Dependency>();
        dependency.write(Dependency {
            object: target,
            next: (*object).dependencies,
        });
        (*object).dependencies = dependency;
    }
}

unsafe fn mark_live(object: *mut Object) {
    unsafe {
        if (*object).marked {
            return;
        }
        (*object).marked = true;
        let mut dependency = (*object).dependencies;
        while !dependency.is_null() {
            mark_live((*dependency).object);
            dependency = (*dependency).next;
        }
    }
}

unsafe fn can_unload() -> bool {
    unsafe {
        UNLOAD_READY
            && (&raw const RtsFlags)
                .add(FLAGS_HEAP_PROFILE)
                .cast::<u32>()
                .read_unaligned()
                == NO_HEAP_PROFILING_VALUE as u32
    }
}

/// Enable native ELF section marking after linker initialization.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initUnloadCheck() {
    unsafe {
        lock();
        UNLOAD_READY = true;
        unlock();
    }
}

/// Disable ELF object unloading during RTS shutdown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitUnloadCheck() {
    unsafe {
        lock();
        UNLOAD_READY = false;
        UNLOAD_PREPARED = false;
        unlock();
    }
}

/// Mark a loaded ELF section and every object that its relocations reference.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markObjectCode(address: *const c_void) {
    unsafe {
        lock();
        if UNLOAD_PREPARED && can_unload() {
            let object = object_containing(address.addr());
            if !object.is_null() {
                mark_live(object);
            }
        }
        unlock();
    }
}

/// Start one major-GC object reachability pass.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prepareUnloadCheck() -> bool {
    unsafe {
        lock();
        if !can_unload() {
            unlock();
            return false;
        }
        object_code_mark_bit = !object_code_mark_bit;
        let mut object = OBJECTS;
        while !object.is_null() {
            (*object).marked = false;
            object = (*object).next;
        }
        UNLOAD_PREPARED = true;
        unlock();
        true
    }
}

/// Release explicitly unloaded ELF objects that major GC did not mark.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn checkUnload() {
    unsafe {
        lock();
        if !UNLOAD_PREPARED || !can_unload() {
            unlock();
            return;
        }
        let mut object = OBJECTS;
        while !object.is_null() {
            if (*object).active || (*object).purged {
                mark_live(object);
            }
            object = (*object).next;
        }
        let mut link = &raw mut OBJECTS;
        while !(*link).is_null() {
            let object = *link;
            if !(*object).active && !(*object).purged && !(*object).marked {
                *link = (*object).next;
                release_object(object);
                n_unloaded_objects -= 1;
            } else {
                link = &raw mut (*object).next;
            }
        }
        UNLOAD_PREPARED = false;
        unlock();
    }
}

unsafe fn strong_definition_exists(name: *const c_char) -> bool {
    unsafe {
        let mut object = OBJECTS;
        while !object.is_null() {
            if (*object).active {
                for index in 0..(*object).symbol_count {
                    let symbol = &*(*object).symbols.add(index);
                    if symbol.section != 0
                        && symbol.binding == STB_GLOBAL_VALUE as u8
                        && strcmp(symbol.name, name) == 0
                    {
                        return true;
                    }
                }
            }
            object = (*object).next;
        }
        false
    }
}

unsafe fn release_object(object: *mut Object) {
    unsafe {
        free_foreign_exports(object);
        let mut dependency = (*object).dependencies;
        while !dependency.is_null() {
            let next = (*dependency).next;
            stgFree(dependency.cast());
            dependency = next;
        }
        for index in 0..(*object).section_count {
            let section = &*(*object).sections.add(index);
            if section.mapped_size != 0 {
                munmap(section.address.cast(), section.mapped_size);
            }
        }
        let mut page = (*object).extras;
        while !page.is_null() {
            let next = (*page).next;
            munmap((*page).address.cast(), 4096);
            stgFree(page.cast());
            page = next;
        }
        stgFree((*object).sections.cast());
        stgFree((*object).symbols.cast());
        stgFree((*object).image.cast());
        stgFree((*object).path.cast());
        stgFree(object.cast());
    }
}

unsafe fn load_image(path: *const c_char, image: *mut u8, length: usize) -> bool {
    unsafe {
        let Some(header) = get::<ElfHeader>(image, length, 0) else {
            stgFree(image.cast());
            return bad(path, c"short ELF header".as_ptr());
        };
        if header.ident[0..4] != *b"\x7fELF"
            || header.ident[4] != 2
            || header.ident[5] != 1
            || header.object_type != ET_REL_VALUE as u16
            || header.machine != EM_X86_64_VALUE as u16
            || header.section_entry_size as usize != ELF_SHDR_BYTES
            || header.section_count == 0
            || !within(
                length,
                header.section_offset,
                header.section_count as u64 * ELF_SHDR_BYTES as u64,
            )
        {
            stgFree(image.cast());
            return bad(
                path,
                c"unsupported or invalid ELF relocatable object".as_ptr(),
            );
        }
        let section_count = header.section_count as usize;
        let object =
            stgCallocBytes(1, size_of::<Object>(), c"ELF object".as_ptr()).cast::<Object>();
        (*object).image = image;
        (*object).image_size = length;
        (*object).section_count = section_count;
        (*object).sections = stgCallocBytes(
            section_count,
            size_of::<Section>(),
            c"ELF sections".as_ptr(),
        )
        .cast();
        (*object).path = {
            let bytes = strlen(path) + 1;
            let copy = stgMallocBytes(bytes, c"ELF path".as_ptr()).cast::<c_char>();
            ptr::copy_nonoverlapping(path, copy, bytes);
            copy
        };
        for index in 0..section_count {
            let Some(sh) = section_header(object, index) else {
                release_object(object);
                return bad(path, c"invalid ELF section header".as_ptr());
            };
            if sh.flags & SHF_ALLOC_VALUE as u64 == 0 {
                continue;
            }
            let Ok(size) = usize::try_from(sh.size) else {
                release_object(object);
                return bad(path, c"ELF section is too large".as_ptr());
            };
            if sh.section_type != SHT_NOBITS_VALUE as u32 && !within(length, sh.offset, sh.size) {
                release_object(object);
                return bad(path, c"ELF section extends past file".as_ptr());
            }
            let (address, mapped_size) = map_section(size);
            if size != 0 && address.is_null() {
                release_object(object);
                return bad(path, c"cannot map ELF section below 2 GiB".as_ptr());
            }
            if sh.section_type != SHT_NOBITS_VALUE as u32 && size != 0 {
                ptr::copy_nonoverlapping(image.add(sh.offset as usize), address, size);
            }
            (*object).sections.add(index).write(Section {
                address,
                size,
                mapped_size,
                flags: sh.flags,
                section_type: sh.section_type,
            });
        }
        let mut symtab_index = None;
        for index in 0..section_count {
            if section_header(object, index)
                .is_some_and(|sh| sh.section_type == SHT_SYMTAB_VALUE as u32)
            {
                symtab_index = Some(index);
                break;
            }
        }
        if let Some(index) = symtab_index {
            let sh = section_header(object, index).unwrap_unchecked();
            let Some(strings) = section_header(object, sh.link as usize) else {
                release_object(object);
                return bad(path, c"ELF symbol string table is missing".as_ptr());
            };
            if sh.entry_size as usize != ELF_SYM_BYTES
                || !within(length, sh.offset, sh.size)
                || !within(length, strings.offset, strings.size)
            {
                release_object(object);
                return bad(path, c"invalid ELF symbol table".as_ptr());
            }
            let count = (sh.size / sh.entry_size) as usize;
            (*object).symbols =
                stgCallocBytes(count, size_of::<Symbol>(), c"ELF symbols".as_ptr()).cast();
            (*object).symbol_count = count;
            (*object).symbol_table = index;
            for sym_index in 0..count {
                let sym =
                    get::<ElfSymbol>(image, length, sh.offset + sym_index as u64 * sh.entry_size)
                        .unwrap_unchecked();
                let Some(name) = symbol_name(image, length, strings, sym.name) else {
                    release_object(object);
                    return bad(path, c"ELF symbol has invalid name".as_ptr());
                };
                let address = match sym.section {
                    0 => 0,
                    section if section == SHN_ABS_VALUE as u16 => sym.value as usize,
                    section if section == SHN_COMMON_VALUE as u16 => {
                        release_object(object);
                        return bad(path, c"ELF common symbols are not supported".as_ptr());
                    }
                    section if section as usize >= section_count => {
                        release_object(object);
                        return bad(path, c"ELF symbol section index is invalid".as_ptr());
                    }
                    section => {
                        let target = &*(*object).sections.add(section as usize);
                        if target.address.is_null() || sym.value > target.size as u64 {
                            release_object(object);
                            return bad(path, c"ELF symbol is outside mapped section".as_ptr());
                        }
                        target.address.addr() + sym.value as usize
                    }
                };
                (*object).symbols.add(sym_index).write(Symbol {
                    name,
                    address,
                    binding: sym.info >> 4,
                    kind: sym.info & 15,
                    section: sym.section,
                });
            }
        }
        for index in 0..(*object).symbol_count {
            let symbol = &*(*object).symbols.add(index);
            if symbol.section != 0
                && symbol.binding == STB_GLOBAL_VALUE as u8
                && strong_definition_exists(symbol.name)
            {
                errorBelch(c"%s: duplicate ELF symbol %s".as_ptr(), path, symbol.name);
                release_object(object);
                return false;
            }
        }
        (*object).active = true;
        (*object).next = OBJECTS;
        OBJECTS = object;
        true
    }
}

unsafe fn read_image(path: *const c_char) -> Option<(*mut u8, usize)> {
    unsafe {
        let file = fopen(path, c"rb".as_ptr());
        if file.is_null() {
            bad(path, c"cannot open object or archive".as_ptr());
            return None;
        }
        if fseek(file, 0, 2) != 0 {
            fclose(file);
            bad(path, c"cannot measure object or archive".as_ptr());
            return None;
        }
        let length = ftell(file);
        if length <= 0 || fseek(file, 0, 0) != 0 {
            fclose(file);
            bad(path, c"empty object or archive".as_ptr());
            return None;
        }
        let image = stgMallocBytes(length as usize, c"object image".as_ptr()).cast::<u8>();
        let read = fread(image.cast(), 1, length as usize, file);
        fclose(file);
        if read != length as usize {
            stgFree(image.cast());
            bad(path, c"cannot read object or archive".as_ptr());
            return None;
        }
        Some((image, length as usize))
    }
}

unsafe fn load_archive_image(path: *const c_char, image: *mut u8, length: usize) -> bool {
    unsafe {
        if length < 68 || core::slice::from_raw_parts(image, 8) != b"!<arch>\n" {
            stgFree(image.cast());
            return bad(path, c"unsupported archive format".as_ptr());
        }
        let mut archive = Archive {
            path: null_mut(),
            image,
            image_size: length,
            symbols: null_mut(),
            symbol_count: 0,
            active: true,
            purged: false,
            next: null_mut(),
        };
        let header = core::slice::from_raw_parts(image.add(8), 60);
        let Some((source, size)) = archive_member(&raw mut archive, 8) else {
            stgFree(image.cast());
            return bad(path, c"invalid GNU archive index".as_ptr());
        };
        if header[0] != b'/' || header[1] != b' ' || size < 4 {
            stgFree(image.cast());
            return bad(path, c"GNU archive symbol index is missing".as_ptr());
        }
        let count = u32::from_be_bytes([
            source.read(),
            source.add(1).read(),
            source.add(2).read(),
            source.add(3).read(),
        ]) as usize;
        let Some(names_start) = count.checked_mul(4).and_then(|bytes| bytes.checked_add(4)) else {
            stgFree(image.cast());
            return bad(path, c"GNU archive index is too large".as_ptr());
        };
        if names_start > size {
            stgFree(image.cast());
            return bad(path, c"GNU archive symbol offsets are truncated".as_ptr());
        }
        let symbols = stgCallocBytes(
            count,
            size_of::<ArchiveSymbol>(),
            c"archive symbols".as_ptr(),
        )
        .cast::<ArchiveSymbol>();
        let mut name_offset = names_start;
        for index in 0..count {
            if name_offset >= size {
                stgFree(symbols.cast());
                stgFree(image.cast());
                return bad(path, c"GNU archive symbol names are truncated".as_ptr());
            }
            let name = source.add(name_offset);
            let mut end = name_offset;
            while end < size && source.add(end).read() != 0 {
                end += 1;
            }
            if end == size {
                stgFree(symbols.cast());
                stgFree(image.cast());
                return bad(path, c"GNU archive symbol name is not terminated".as_ptr());
            }
            let offset = index * 4 + 4;
            let member_offset = u32::from_be_bytes([
                source.add(offset).read(),
                source.add(offset + 1).read(),
                source.add(offset + 2).read(),
                source.add(offset + 3).read(),
            ]) as usize;
            if archive_member(&raw mut archive, member_offset).is_none() {
                stgFree(symbols.cast());
                stgFree(image.cast());
                return bad(path, c"GNU archive member offset is invalid".as_ptr());
            }
            symbols.add(index).write(ArchiveSymbol {
                name: name.cast(),
                member_offset,
                loaded: false,
            });
            name_offset = end + 1;
        }
        let bytes = strlen(path) + 1;
        archive.path = stgMallocBytes(bytes, c"archive path".as_ptr()).cast();
        ptr::copy_nonoverlapping(path, archive.path, bytes);
        archive.symbols = symbols;
        archive.symbol_count = count;
        let record =
            stgMallocBytes(size_of::<Archive>(), c"GNU archive".as_ptr()).cast::<Archive>();
        archive.next = ARCHIVES;
        record.write(archive);
        ARCHIVES = record;
        true
    }
}

/// Index a GNU archive. Extract ELF members when a symbol is requested.
unsafe fn load_archive(path: *const c_char) -> isize {
    unsafe {
        if !find_archive(path).is_null() {
            return 1;
        }
        let Some((image, length)) = read_image(path) else {
            return 0;
        };
        load_archive_image(path, image, length) as isize
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loadArchive(path: *const c_char) -> isize {
    unsafe {
        lock();
        let result = load_archive(path);
        unlock();
        result
    }
}

/// Load an x86-64 ELF relocatable object and publish its definitions.
///
/// # Safety
///
/// `path` must be a C string. The caller must serialize linker operations.
unsafe fn load_obj(path: *const c_char) -> isize {
    unsafe {
        if !find_loaded(path).is_null() || !find_archive(path).is_null() {
            return 1;
        }
        let Some((image, length)) = read_image(path) else {
            return 0;
        };
        if length >= 8 && core::slice::from_raw_parts(image, 8) == b"!<arch>\n" {
            return load_archive_image(path, image, length) as isize;
        }
        if load_image(path, image, length) {
            1
        } else {
            0
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn loadObj(path: *const c_char) -> isize {
    unsafe {
        lock();
        let result = load_obj(path);
        unlock();
        result
    }
}

unsafe fn relocation_target(object: *mut Object, symbol_index: usize) -> Option<(usize, u8)> {
    unsafe {
        if symbol_index >= (*object).symbol_count {
            return None;
        }
        let symbol = &*(*object).symbols.add(symbol_index);
        if symbol.section != 0 {
            return Some((symbol.address, symbol.kind));
        }
        let address = find_symbol(symbol.name);
        if address == 0 && symbol.binding != STB_WEAK_VALUE as u8 {
            errorBelch(
                c"%s: unknown ELF symbol %s".as_ptr(),
                (*object).path,
                symbol.name,
            );
            None
        } else {
            if address != 0 {
                add_dependency(object, address);
            }
            Some((address, symbol.kind))
        }
    }
}

unsafe fn relocate(
    object: *mut Object,
    place: *mut u8,
    kind: u32,
    symbol: usize,
    addend: i64,
) -> bool {
    unsafe {
        if kind == 0 {
            return true;
        }
        let Some((target, symbol_kind)) = relocation_target(object, symbol) else {
            return false;
        };
        let mut value = (target as i128) + (addend as i128);
        let p = place.addr() as i128;
        match kind as usize {
            R_X86_64_64_VALUE => place.cast::<u64>().write_unaligned(value as u64),
            R_X86_64_PC64_VALUE => place.cast::<i64>().write_unaligned((value - p) as i64),
            R_X86_64_32_VALUE => {
                if !(0..=u32::MAX as i128).contains(&value) {
                    return bad((*object).path, c"R_X86_64_32 is out of range".as_ptr());
                }
                place.cast::<u32>().write_unaligned(value as u32);
            }
            R_X86_64_32S_VALUE => {
                if !(i32::MIN as i128..=i32::MAX as i128).contains(&value) {
                    return bad((*object).path, c"R_X86_64_32S is out of range".as_ptr());
                }
                place.cast::<i32>().write_unaligned(value as i32);
            }
            R_X86_64_PC32_VALUE | R_X86_64_PLT32_VALUE => {
                if !(i32::MIN as i128..=i32::MAX as i128).contains(&(value - p)) {
                    if kind as usize != R_X86_64_PLT32_VALUE && symbol_kind != STT_FUNC_VALUE as u8
                    {
                        return bad(
                            (*object).path,
                            c"R_X86_64_PC32 data target is out of range".as_ptr(),
                        );
                    }
                    let thunk = extra_slot(object, true, 16);
                    if thunk.is_null() {
                        return bad((*object).path, c"cannot allocate ELF jump island".as_ptr());
                    }
                    ptr::copy_nonoverlapping(b"\xff\x25\x00\x00\x00\x00".as_ptr(), thunk, 6);
                    thunk.add(6).cast::<u64>().write_unaligned(target as u64);
                    value = thunk.addr() as i128 + addend as i128;
                }
                if !(i32::MIN as i128..=i32::MAX as i128).contains(&(value - p)) {
                    return bad((*object).path, c"ELF jump island is out of range".as_ptr());
                }
                place.cast::<i32>().write_unaligned((value - p) as i32);
            }
            R_X86_64_GOTPCREL_VALUE | R_X86_64_GOTPCRELX_VALUE | R_X86_64_REX_GOTPCRELX_VALUE => {
                let got = extra_slot(object, false, 8);
                if got.is_null() {
                    return bad((*object).path, c"cannot allocate ELF GOT slot".as_ptr());
                }
                got.cast::<u64>().write_unaligned(target as u64);
                value = got.addr() as i128 + addend as i128 - p;
                if !(i32::MIN as i128..=i32::MAX as i128).contains(&value) {
                    return bad((*object).path, c"ELF GOT slot is out of range".as_ptr());
                }
                place.cast::<i32>().write_unaligned(value as i32);
            }
            _ => return bad((*object).path, c"unsupported ELF relocation type".as_ptr()),
        }
        true
    }
}

unsafe fn resolve_one(object: *mut Object) -> bool {
    unsafe {
        if (*object).resolved || !(*object).active {
            return true;
        }
        for section_index in 0..(*object).section_count {
            let Some(sh) = section_header(object, section_index) else {
                return false;
            };
            if sh.section_type != SHT_RELA_VALUE as u32 {
                continue;
            }
            if sh.link as usize != (*object).symbol_table
                || sh.entry_size as usize != ELF_RELA_BYTES
                || !within((*object).image_size, sh.offset, sh.size)
                || sh.info as usize >= (*object).section_count
            {
                return bad((*object).path, c"invalid ELF relocation section".as_ptr());
            }
            let target_section = &*(*object).sections.add(sh.info as usize);
            if target_section.address.is_null() {
                continue;
            }
            for index in 0..(sh.size / sh.entry_size) as usize {
                let Some(rela) = get::<ElfRela>(
                    (*object).image,
                    (*object).image_size,
                    sh.offset + index as u64 * sh.entry_size,
                ) else {
                    return false;
                };
                let kind = rela.info as u32;
                let width =
                    if kind as usize == R_X86_64_64_VALUE || kind as usize == R_X86_64_PC64_VALUE {
                        8
                    } else {
                        4
                    };
                if !within(target_section.size, rela.offset, width) {
                    return bad(
                        (*object).path,
                        c"ELF relocation is outside section".as_ptr(),
                    );
                }
                let place = target_section.address.add(rela.offset as usize);
                if !relocate(object, place, kind, (rela.info >> 32) as usize, rela.addend) {
                    return false;
                }
            }
        }
        for index in 0..(*object).section_count {
            let section = &*(*object).sections.add(index);
            if section.mapped_size == 0 {
                continue;
            }
            let mode = if section.flags & SHF_EXECINSTR_VALUE as u64 != 0 {
                PROT_READ_VALUE | PROT_EXEC_VALUE
            } else if section.flags & SHF_WRITE_VALUE as u64 == 0 {
                PROT_READ_VALUE
            } else {
                continue;
            };
            if mprotect(section.address.cast(), section.mapped_size, mode as c_int) != 0 {
                return bad(
                    (*object).path,
                    c"cannot protect relocated ELF section".as_ptr(),
                );
            }
        }
        let mut page = (*object).extras;
        while !page.is_null() {
            if (*page).executable
                && mprotect(
                    (*page).address.cast(),
                    4096,
                    (PROT_READ_VALUE | PROT_EXEC_VALUE) as c_int,
                ) != 0
            {
                return bad((*object).path, c"cannot protect ELF jump island".as_ptr());
            }
            page = (*page).next;
        }
        for index in 0..(*object).section_count {
            let section = &*(*object).sections.add(index);
            if section.section_type == SHT_INIT_ARRAY_VALUE as u32
                && section.size % size_of::<usize>() != 0
            {
                return bad((*object).path, c"invalid ELF init array".as_ptr());
            }
        }
        (*object).resolved = true;
        ghc_rust_foreign_exports_begin_loading(object.cast());
        for index in 0..(*object).section_count {
            let section = &*(*object).sections.add(index);
            if section.section_type == SHT_INIT_ARRAY_VALUE as u32 {
                for entry in 0..section.size / size_of::<usize>() {
                    let address = section
                        .address
                        .add(entry * size_of::<usize>())
                        .cast::<usize>()
                        .read_unaligned();
                    if address != 0 && address != usize::MAX {
                        let callback: unsafe extern "C" fn() = transmute(address);
                        callback();
                    }
                }
            }
        }
        ghc_rust_foreign_exports_finish_loading(Some(check_foreign_exports), foreign_exports_head);
        true
    }
}

/// Apply supported x86-64 RELA relocations and run each initializer once.
unsafe fn resolve_objs() -> isize {
    unsafe {
        loop {
            let mut unresolved = false;
            let mut object = OBJECTS;
            while !object.is_null() {
                if (*object).active && !(*object).resolved {
                    unresolved = true;
                    if !resolve_one(object) {
                        return 0;
                    }
                }
                object = (*object).next;
            }
            if !unresolved {
                return 1;
            }
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn resolveObjs() -> isize {
    unsafe {
        lock();
        let result = resolve_objs();
        unlock();
        result
    }
}

/// Find a published ELF definition, then search loaded shared objects.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lookupSymbol(name: *const c_char) -> *mut c_void {
    unsafe {
        lock();
        let address = find_symbol(name);
        let result = if address == 0 || resolve_objs() == 0 {
            null_mut()
        } else {
            find_symbol(name) as *mut c_void
        };
        unlock();
        result
    }
}

unsafe fn unload_obj(path: *const c_char) -> isize {
    unsafe {
        let mut unloaded = false;
        let mut object = OBJECTS;
        while !object.is_null() {
            if ((*object).active || (*object).purged) && strcmp((*object).path, path) == 0 {
                (*object).active = false;
                (*object).purged = false;
                free_foreign_exports(object);
                n_unloaded_objects += 1;
                unloaded = true;
            }
            object = (*object).next;
        }
        let mut archive = ARCHIVES;
        while !archive.is_null() {
            if ((*archive).active || (*archive).purged) && strcmp((*archive).path, path) == 0 {
                (*archive).active = false;
                (*archive).purged = false;
                unloaded = true;
            }
            archive = (*archive).next;
        }
        unloaded as isize
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn unloadObj(path: *const c_char) -> isize {
    unsafe {
        lock();
        let result = unload_obj(path);
        unlock();
        result
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn purgeObj(path: *const c_char) -> isize {
    unsafe {
        lock();
        let mut purged = false;
        let mut object = OBJECTS;
        while !object.is_null() {
            if ((*object).active || (*object).purged) && strcmp((*object).path, path) == 0 {
                (*object).active = false;
                (*object).purged = true;
                free_foreign_exports(object);
                purged = true;
            }
            object = (*object).next;
        }
        let mut archive = ARCHIVES;
        while !archive.is_null() {
            if ((*archive).active || (*archive).purged) && strcmp((*archive).path, path) == 0 {
                (*archive).active = false;
                (*archive).purged = true;
                purged = true;
            }
            archive = (*archive).next;
        }
        unlock();
        purged as isize
    }
}

/// Release object mappings once the RTS has stopped executing Haskell code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_exit_elf_objects() {
    unsafe {
        lock();
        let mut object = OBJECTS;
        OBJECTS = null_mut();
        while !object.is_null() {
            let next = (*object).next;
            release_object(object);
            object = next;
        }
        let mut archive = ARCHIVES;
        ARCHIVES = null_mut();
        while !archive.is_null() {
            let next = (*archive).next;
            stgFree((*archive).symbols.cast());
            stgFree((*archive).image.cast());
            stgFree((*archive).path.cast());
            stgFree(archive.cast());
            archive = next;
        }
        unlock();
    }
}
