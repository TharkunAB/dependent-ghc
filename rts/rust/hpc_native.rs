#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr::{self, null_mut};

include!(env!("HPC_NATIVE_LAYOUT_RS"));

#[repr(C)]
pub struct HpcModuleInfo {
    mod_name: *mut c_char,
    tick_count: u32,
    hash_no: u32,
    tix_arr: *mut u64,
    from_file: bool,
    next: *mut HpcModuleInfo,
}

#[repr(C)]
struct Module {
    info: HpcModuleInfo,
    next_all: *mut Module,
}

#[repr(C)]
struct Reader {
    file: *mut c_void,
    current: c_int,
}

const _: () = {
    assert!(size_of::<HpcModuleInfo>() == HPC_MODULE_BYTES);
    assert!(offset_of!(HpcModuleInfo, mod_name) == HPC_MOD_NAME);
    assert!(offset_of!(HpcModuleInfo, tick_count) == HPC_TICK_COUNT);
    assert!(offset_of!(HpcModuleInfo, hash_no) == HPC_HASH_NUMBER);
    assert!(offset_of!(HpcModuleInfo, tix_arr) == HPC_TIX_ARRAY);
    assert!(offset_of!(HpcModuleInfo, from_file) == HPC_FROM_FILE);
    assert!(offset_of!(HpcModuleInfo, next) == HPC_NEXT);
    assert!(HPC_WORD64_BYTES == size_of::<u64>());
};

#[unsafe(no_mangle)]
static mut modules: *mut HpcModuleInfo = null_mut();

static mut ALL_MODULES: *mut Module = null_mut();
static mut HPC_INITED: bool = false;
static mut HPC_PID: c_int = 0;
static mut TIX_FILENAME: *mut c_char = null_mut();

unsafe extern "C" {
    static RtsFlags: u8;
    static prog_name: *mut c_char;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgCallocBytes(count: usize, size: usize, label: *const c_char) -> *mut c_void;
    fn stgReallocBytes(ptr: *mut c_void, size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn strlen(text: *const c_char) -> usize;
    fn strcmp(left: *const c_char, right: *const c_char) -> c_int;
    fn getenv(name: *const c_char) -> *mut c_char;
    fn getpid() -> c_int;
    fn mkdir(path: *const c_char, mode: u32) -> c_int;
    fn snprintf(buffer: *mut c_char, size: usize, format: *const c_char, ...) -> c_int;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fclose(file: *mut c_void) -> c_int;
    fn getc(file: *mut c_void) -> c_int;
    fn fprintf(file: *mut c_void, format: *const c_char, ...) -> c_int;
    fn errorBelch(format: *const c_char, ...);
    fn stg_exit(status: c_int) -> !;
}

unsafe fn flag_bool(offset: usize) -> bool {
    unsafe { (&raw const RtsFlags).cast::<u8>().add(offset).read() != 0 }
}

unsafe fn flag_int(offset: usize) -> c_int {
    unsafe {
        (&raw const RtsFlags)
            .cast::<u8>()
            .add(offset)
            .cast::<c_int>()
            .read_unaligned()
    }
}

unsafe fn failure(message: *const c_char) -> ! {
    unsafe {
        errorBelch(c"Hpc failure: %s".as_ptr(), message);
        if !TIX_FILENAME.is_null() {
            errorBelch(c"perhaps remove %s".as_ptr(), TIX_FILENAME);
        }
        stg_exit(1)
    }
}

unsafe fn alloc_module(info: HpcModuleInfo) -> *mut Module {
    unsafe {
        let module =
            stgMallocBytes(size_of::<Module>(), c"HpcModuleInfo".as_ptr()).cast::<Module>();
        module.write(Module {
            info,
            next_all: ALL_MODULES,
        });
        ALL_MODULES = module;
        module
    }
}

unsafe fn find_module(name: *const c_char) -> *mut Module {
    unsafe {
        let mut current = ALL_MODULES;
        while !current.is_null() {
            if strcmp((*current).info.mod_name, name) == 0 {
                return current;
            }
            current = (*current).next_all;
        }
        null_mut()
    }
}

unsafe fn link_registered(module: *mut Module) {
    unsafe {
        (*module).info.next = modules;
        modules = &raw mut (*module).info;
    }
}

unsafe fn zero_ticks(array: *mut u64, count: u32) {
    unsafe {
        for index in 0..count as usize {
            array.add(index).write(0);
        }
    }
}

/// Register one compiler-generated coverage tick array.
///
/// # Safety
///
/// `name` and `array` must remain live until RTS shutdown.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_hpc_module(name: *mut c_char, count: u32, hash: u32, array: *mut u64) {
    unsafe {
        let existing = find_module(name);
        if existing.is_null() {
            zero_ticks(array, count);
            let module = alloc_module(HpcModuleInfo {
                mod_name: name,
                tick_count: count,
                hash_no: hash,
                tix_arr: array,
                from_file: false,
                next: null_mut(),
            });
            link_registered(module);
            return;
        }
        let info = &raw mut (*existing).info;
        if (*info).tick_count != count {
            failure(c"inconsistent number of tick boxes".as_ptr());
        }
        if (*info).hash_no != hash {
            failure(c"module mismatch with .tix/.mix file hash number".as_ptr());
        }
        if (*info).from_file {
            ptr::copy_nonoverlapping((*info).tix_arr, array, count as usize);
            stgFree((*info).mod_name.cast());
            stgFree((*info).tix_arr.cast());
            (*info).mod_name = name;
            (*info).tix_arr = array;
            (*info).from_file = false;
            link_registered(existing);
        } else {
            ptr::copy_nonoverlapping((*info).tix_arr, array, count as usize);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn hs_hpc_rootModule() -> *mut HpcModuleInfo {
    unsafe { modules }
}

unsafe fn advance(reader: &mut Reader) {
    reader.current = unsafe { getc(reader.file) };
}

unsafe fn whitespace(reader: &mut Reader) {
    while matches!(reader.current, 9 | 10 | 13 | 32) {
        unsafe { advance(reader) };
    }
}

unsafe fn expect(reader: &mut Reader, byte: u8) {
    if reader.current != byte as c_int {
        unsafe { failure(c"parse error when reading .tix file".as_ptr()) };
    }
    unsafe { advance(reader) };
}

unsafe fn word(reader: &mut Reader) -> u64 {
    let mut value = 0_u64;
    let mut seen = false;
    while (b'0' as c_int..=b'9' as c_int).contains(&reader.current) {
        seen = true;
        value = match value
            .checked_mul(10)
            .and_then(|n| n.checked_add((reader.current - b'0' as c_int) as u64))
        {
            Some(value) => value,
            None => unsafe { failure(c"number overflow in .tix file".as_ptr()) },
        };
        unsafe { advance(reader) };
    }
    if !seen {
        unsafe { failure(c"missing number in .tix file".as_ptr()) };
    }
    value
}

unsafe fn quoted_name(reader: &mut Reader) -> *mut c_char {
    unsafe { expect(reader, b'"') };
    let mut capacity = 32_usize;
    let mut name = unsafe { stgMallocBytes(capacity, c"Hpc.expectString".as_ptr()) }.cast::<u8>();
    let mut length = 0_usize;
    while reader.current != b'"' as c_int {
        if reader.current < 0 || reader.current > 255 {
            unsafe { failure(c"unterminated name in .tix file".as_ptr()) };
        }
        if length + 1 >= capacity {
            capacity = match capacity.checked_mul(2) {
                Some(capacity) => capacity,
                None => unsafe { failure(c"name too long in .tix file".as_ptr()) },
            };
            name = unsafe { stgReallocBytes(name.cast(), capacity, c"Hpc.expectString".as_ptr()) }
                .cast();
        }
        unsafe { name.add(length).write(reader.current as u8) };
        length += 1;
        unsafe { advance(reader) };
    }
    unsafe {
        name.add(length).write(0);
        expect(reader, b'"');
    }
    name.cast()
}

unsafe fn read_tix(file: *mut c_void) {
    let mut reader = Reader {
        file,
        current: unsafe { getc(file) },
    };
    unsafe {
        whitespace(&mut reader);
        for byte in b"Tix" {
            expect(&mut reader, *byte);
        }
        whitespace(&mut reader);
        expect(&mut reader, b'[');
        whitespace(&mut reader);
        while reader.current != b']' as c_int {
            for byte in b"TixModule" {
                expect(&mut reader, *byte);
            }
            whitespace(&mut reader);
            let name = quoted_name(&mut reader);
            whitespace(&mut reader);
            let hash = word(&mut reader);
            whitespace(&mut reader);
            let count = word(&mut reader);
            if hash > u32::MAX as u64 || count > u32::MAX as u64 {
                failure(c"module metadata overflow in .tix file".as_ptr());
            }
            let count = count as u32;
            let values =
                stgCallocBytes(count as usize, size_of::<u64>(), c"readTix".as_ptr()).cast::<u64>();
            whitespace(&mut reader);
            expect(&mut reader, b'[');
            whitespace(&mut reader);
            for index in 0..count as usize {
                values.add(index).write(word(&mut reader));
                whitespace(&mut reader);
                if reader.current == b',' as c_int {
                    expect(&mut reader, b',');
                    whitespace(&mut reader);
                }
            }
            expect(&mut reader, b']');
            whitespace(&mut reader);
            let existing = find_module(name);
            if existing.is_null() {
                alloc_module(HpcModuleInfo {
                    mod_name: name,
                    tick_count: count,
                    hash_no: hash as u32,
                    tix_arr: values,
                    from_file: true,
                    next: null_mut(),
                });
            } else {
                let info = &raw mut (*existing).info;
                if (*info).hash_no != hash as u32 || (*info).tick_count != count {
                    failure(c"module mismatch with .tix/.mix file".as_ptr());
                }
                ptr::copy_nonoverlapping(values, (*info).tix_arr, count as usize);
                stgFree(values.cast());
                stgFree(name.cast());
            }
            if reader.current == b',' as c_int {
                expect(&mut reader, b',');
                whitespace(&mut reader);
            } else if reader.current != b']' as c_int {
                failure(c"parse error when reading .tix file".as_ptr());
            }
        }
        expect(&mut reader, b']');
        whitespace(&mut reader);
        if reader.current != -1 {
            failure(c"trailing data in .tix file".as_ptr());
        }
        fclose(file);
    }
}

unsafe fn copy_string(text: *const c_char) -> *mut c_char {
    unsafe {
        let length = strlen(text) + 1;
        let copy = stgMallocBytes(length, c"Hpc.filename".as_ptr()).cast::<c_char>();
        ptr::copy_nonoverlapping(text, copy, length);
        copy
    }
}

unsafe fn make_filename() -> *mut c_char {
    unsafe {
        let explicit = getenv(c"HPCTIXFILE".as_ptr());
        if !explicit.is_null() {
            return copy_string(explicit);
        }
        if prog_name.is_null() {
            failure(c"program name is not initialized".as_ptr());
        }
        let directory = getenv(c"HPCTIXDIR".as_ptr());
        if !directory.is_null() {
            mkdir(directory, 0o777);
            let size = strlen(directory) + strlen(prog_name) + 32;
            let path = stgMallocBytes(size, c"Hpc.startupHpc".as_ptr()).cast::<c_char>();
            snprintf(
                path,
                size,
                c"%s/%s-%d.tix".as_ptr(),
                directory,
                prog_name,
                HPC_PID,
            );
            path
        } else {
            let size = strlen(prog_name) + 5;
            let path = stgMallocBytes(size, c"Hpc.startupHpc".as_ptr()).cast::<c_char>();
            snprintf(path, size, c"%s.tix".as_ptr(), prog_name);
            path
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn startupHpc() {
    unsafe {
        if ALL_MODULES.is_null() || HPC_INITED {
            return;
        }
        HPC_INITED = true;
        HPC_PID = getpid();
        TIX_FILENAME = make_filename();
        let read_mode = flag_int(FLAGS_HPC_READ);
        if read_mode == HPC_READ_IMPLICIT_VALUE as c_int
            || read_mode == HPC_READ_EXPLICIT_VALUE as c_int
        {
            let file = fopen(TIX_FILENAME, c"r".as_ptr());
            if !file.is_null() {
                if read_mode == HPC_READ_IMPLICIT_VALUE as c_int {
                    errorBelch(c"Hpc: reading an existing .tix file by default".as_ptr());
                }
                read_tix(file);
            }
        }
    }
}

unsafe fn write_tix(file: *mut c_void) {
    unsafe {
        fprintf(file, c"Tix [".as_ptr());
        let mut current = modules;
        let mut comma = false;
        while !current.is_null() {
            if comma {
                fprintf(file, c",".as_ptr());
            }
            comma = true;
            fprintf(
                file,
                c" TixModule \"%s\" %u %u [".as_ptr(),
                (*current).mod_name,
                (*current).hash_no,
                (*current).tick_count,
            );
            for index in 0..(*current).tick_count as usize {
                if index != 0 {
                    fprintf(file, c",".as_ptr());
                }
                fprintf(file, c"%lu".as_ptr(), (*current).tix_arr.add(index).read());
            }
            fprintf(file, c"]".as_ptr());
            current = (*current).next;
        }
        fprintf(file, c"]\n".as_ptr());
        fclose(file);
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitHpc() {
    unsafe {
        if !HPC_INITED {
            return;
        }
        if HPC_PID == getpid() && flag_bool(FLAGS_HPC_WRITE) {
            let file = fopen(TIX_FILENAME, c"w+".as_ptr());
            if !file.is_null() {
                write_tix(file);
            }
        }
        let mut current = ALL_MODULES;
        while !current.is_null() {
            let next = (*current).next_all;
            if (*current).info.from_file {
                stgFree((*current).info.mod_name.cast());
                stgFree((*current).info.tix_arr.cast());
            }
            stgFree(current.cast());
            current = next;
        }
        ALL_MODULES = null_mut();
        modules = null_mut();
        stgFree(TIX_FILENAME.cast());
        TIX_FILENAME = null_mut();
        HPC_INITED = false;
    }
}
