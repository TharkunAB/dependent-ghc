#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr::{self, null_mut};
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("LINKER_NATIVE_DSO_LAYOUT_RS"));

#[repr(C, align(8))]
struct Mutex([u8; 40]);

const _: () = {
    assert!(PTHREAD_MUTEX_BYTES == size_of::<Mutex>());
    assert!(PTHREAD_MUTEX_ALIGNMENT == align_of::<Mutex>());
    assert!(PTHREAD_ONCE_BYTES == size_of::<c_int>());
    assert!(FOREIGN_EXPORTS_BYTES == size_of::<ForeignExportsList>());
    assert!(FOREIGN_EXPORTS_NEXT == offset_of!(ForeignExportsList, next));
    assert!(FOREIGN_EXPORTS_COUNT == offset_of!(ForeignExportsList, n_entries));
    assert!(FOREIGN_EXPORTS_OBJECT == offset_of!(ForeignExportsList, oc));
    assert!(FOREIGN_EXPORTS_ROOTS == offset_of!(ForeignExportsList, stable_ptrs));
};

#[repr(C)]
struct ForeignExportsList {
    next: *mut ForeignExportsList,
    n_entries: c_int,
    oc: *mut c_void,
    stable_ptrs: *mut *mut c_void,
}

#[repr(C)]
struct NativeObject {
    path: *mut c_char,
    handle: *mut c_void,
    active: bool,
    foreign_exports: *mut ForeignExportsList,
    next: *mut NativeObject,
}

static mut LINKER_MUTEX: Mutex = Mutex([0; 40]);
static mut LINKER_ONCE: c_int = 0;
static mut NATIVE_OBJECTS: *mut NativeObject = null_mut();
static LINKER_INIT_DONE: AtomicBool = AtomicBool::new(false);
static RETAIN_CAFS: AtomicBool = AtomicBool::new(true);

unsafe extern "C" {
    #[cfg(not(ghc_rts_profiling))]
    static stg_upd_frame_info: u8;
    static stg_INTLIKE_closure: u8;
    #[cfg(not(ghc_rts_profiling))]
    static stg_ap_p_fast: u8;
    fn newRetainedCAF(reg: *mut u8, caf: *mut u8) -> *mut u8;
    fn newGCdCAF(reg: *mut u8, caf: *mut u8) -> *mut u8;
    fn pthread_once(once: *mut c_int, init: extern "C" fn()) -> c_int;
    fn pthread_mutex_init(mutex: *mut Mutex, attr: *const c_void) -> c_int;
    fn pthread_mutex_lock(mutex: *mut Mutex) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut Mutex) -> c_int;
    fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *mut c_char;
    fn fopen(path: *const c_char, mode: *const c_char) -> *mut c_void;
    fn fgets(line: *mut c_char, size: c_int, file: *mut c_void) -> *mut c_char;
    fn fclose(file: *mut c_void) -> c_int;
    fn strlen(text: *const c_char) -> usize;
    fn strcmp(left: *const c_char, right: *const c_char) -> c_int;
    fn strstr(haystack: *const c_char, needle: *const c_char) -> *mut c_char;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn freeStablePtr(pointer: *mut c_void);
    fn ghc_rust_foreign_exports_begin_loading(object: *mut c_void);
    fn ghc_rust_foreign_exports_enqueue(exports: *mut ForeignExportsList);
    fn ghc_rust_foreign_exports_process(
        check: Option<unsafe extern "C" fn(*mut ForeignExportsList)>,
        head: unsafe extern "C" fn(*mut c_void) -> *mut *mut ForeignExportsList,
    );
    fn ghc_rust_foreign_exports_finish_loading(
        check: Option<unsafe extern "C" fn(*mut ForeignExportsList)>,
        head: unsafe extern "C" fn(*mut c_void) -> *mut *mut ForeignExportsList,
    );
    fn ghc_rust_exit_elf_objects();
    fn barf(format: *const c_char, ...) -> !;
}

extern "C" fn init_mutex() {
    if unsafe { pthread_mutex_init(&raw mut LINKER_MUTEX, ptr::null()) } != 0 {
        unsafe { barf(c"native linker mutex initialization failed".as_ptr()) };
    }
}

unsafe fn lock() {
    unsafe {
        if pthread_once(&raw mut LINKER_ONCE, init_mutex) != 0
            || pthread_mutex_lock(&raw mut LINKER_MUTEX) != 0
        {
            barf(c"native linker lock failed".as_ptr());
        }
    }
}

unsafe fn unlock() {
    if unsafe { pthread_mutex_unlock(&raw mut LINKER_MUTEX) } != 0 {
        unsafe { barf(c"native linker unlock failed".as_ptr()) };
    }
}

unsafe fn copy_string(text: *const c_char) -> *mut c_char {
    unsafe {
        let length = strlen(text) + 1;
        let copy = stgMallocBytes(length, c"native linker string".as_ptr()).cast::<c_char>();
        ptr::copy_nonoverlapping(text, copy, length);
        copy
    }
}

unsafe fn copy_error(slot: *mut *mut c_char, message: *const c_char) {
    if !slot.is_null() {
        unsafe {
            let message = if message.is_null() {
                c"loadNativeObj: unknown dynamic loader error".as_ptr()
            } else {
                message
            };
            slot.write(copy_string(message));
        }
    }
}

unsafe fn open_dso(path: *const c_char, object: *mut NativeObject) -> *mut c_void {
    unsafe {
        for mode in [RTLD_NOW_VALUE, RTLD_LAZY_VALUE] {
            ghc_rust_foreign_exports_begin_loading(object.cast());
            let handle = dlopen(path, (mode | RTLD_LOCAL_VALUE) as c_int);
            ghc_rust_foreign_exports_finish_loading(
                Some(check_foreign_exports),
                foreign_exports_head,
            );
            if !handle.is_null() {
                return handle;
            }
        }
        null_mut()
    }
}

// Some Linux .so files are linker scripts. Load the first GROUP or INPUT member.
unsafe fn open_linker_script(error: *const c_char, object: *mut NativeObject) -> *mut c_void {
    unsafe {
        if error.is_null() {
            return null_mut();
        }
        let invalid = strstr(error, c": invalid ELF header".as_ptr());
        if invalid.is_null() {
            return null_mut();
        }
        let path_len = invalid.offset_from(error) as usize;
        let mut path = [0 as c_char; 1024];
        if path_len == 0 || path_len >= path.len() {
            return null_mut();
        }
        ptr::copy_nonoverlapping(error, path.as_mut_ptr(), path_len);
        let file = fopen(path.as_ptr(), c"r".as_ptr());
        if file.is_null() {
            return null_mut();
        }
        let mut line = [0 as c_char; 1024];
        let mut handle = null_mut();
        while !fgets(line.as_mut_ptr(), line.len() as c_int, file).is_null() {
            let group = strstr(line.as_ptr(), c"GROUP".as_ptr());
            let input = strstr(line.as_ptr(), c"INPUT".as_ptr());
            if group.is_null() && input.is_null() {
                continue;
            }
            let mut member = if group.is_null() || (!input.is_null() && input < group) {
                input.add(5)
            } else {
                group.add(5)
            };
            while matches!(*member as u8, b' ' | b'\t') {
                member = member.add(1);
            }
            if *member as u8 != b'(' {
                continue;
            }
            member = member.add(1);
            while matches!(*member as u8, b' ' | b'\t') {
                member = member.add(1);
            }
            let start = member;
            while !matches!(*member as u8, 0 | b' ' | b'\t' | b')' | b'\n') {
                member = member.add(1);
            }
            if member != start {
                *member = 0;
                handle = open_dso(start, object);
                break;
            }
        }
        fclose(file);
        handle
    }
}

unsafe extern "C" fn foreign_exports_head(object: *mut c_void) -> *mut *mut ForeignExportsList {
    unsafe { &raw mut (*object.cast::<NativeObject>()).foreign_exports }
}

unsafe extern "C" fn check_foreign_exports(exports: *mut ForeignExportsList) {
    if unsafe { !(*exports).stable_ptrs.is_null() } {
        unsafe { barf(c"foreign exports already own stable pointers".as_ptr()) };
    }
}

unsafe extern "C" fn unexpected_foreign_owner(_: *mut c_void) -> *mut *mut ForeignExportsList {
    unsafe { barf(c"startup foreign export has an unexpected object owner".as_ptr()) }
}

/// Queue one constructor's foreign exports without allocating in the constructor.
///
/// # Safety
///
/// `exports` must be a live list node with empty ownership fields.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn registerForeignExports(exports: *mut ForeignExportsList) {
    unsafe {
        if exports.is_null()
            || !(*exports).next.is_null()
            || !(*exports).oc.is_null()
            || !(*exports).stable_ptrs.is_null()
            || (*exports).n_entries < 0
        {
            barf(c"invalid foreign export registration".as_ptr());
        }
        ghc_rust_foreign_exports_enqueue(exports);
    }
}

/// Root exports registered by constructors before the linker was active.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn processForeignExports() {
    unsafe {
        lock();
        ghc_rust_foreign_exports_process(Some(check_foreign_exports), unexpected_foreign_owner);
        unlock();
    }
}

unsafe fn free_foreign_exports(object: *mut NativeObject) {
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

unsafe fn find_path(path: *const c_char) -> *mut NativeObject {
    unsafe {
        let mut object = NATIVE_OBJECTS;
        while !object.is_null() {
            if strcmp((*object).path, path) == 0 {
                return object;
            }
            object = (*object).next;
        }
        null_mut()
    }
}

/// Set the CAF policy and initialize the native linker lock once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initLinker_(retain_cafs: c_int) {
    unsafe {
        lock();
        if !LINKER_INIT_DONE.swap(true, Ordering::Relaxed) {
            RETAIN_CAFS.store(retain_cafs != 0, Ordering::Relaxed);
        }
        unlock();
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn initLinker() {
    unsafe { initLinker_(1) };
}

// Note [Native RTS symbols in GHCi]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Static RTS symbols can be present in the process symbol table but absent
// from its dynamic symbol table. dlsym cannot find those names. Return the
// addresses of RTS providers that loaded objects reference. The CAF name
// follows the selected retention policy, as it does in the C RTS linker.
unsafe fn builtin_rts_symbol(name: *const c_char) -> *mut c_void {
    unsafe {
        if strcmp(name, c"stg_INTLIKE_closure".as_ptr()) == 0 {
            return (&raw const stg_INTLIKE_closure).cast_mut().cast();
        }
        if strcmp(name, c"newCAF".as_ptr()) == 0 {
            return if RETAIN_CAFS.load(Ordering::Relaxed) {
                newRetainedCAF as *mut c_void
            } else {
                newGCdCAF as *mut c_void
            };
        }
        #[cfg(not(ghc_rts_profiling))]
        {
            if strcmp(name, c"stg_upd_frame_info".as_ptr()) == 0 {
                return (&raw const stg_upd_frame_info).cast_mut().cast();
            }
            if strcmp(name, c"stg_ap_p_fast".as_ptr()) == 0 {
                return (&raw const stg_ap_p_fast).cast_mut().cast();
            }
        }
        null_mut()
    }
}

/// Resolve one name from the RTS, loaded shared objects, or process image.
///
/// This is the dynamic half of the native object linker's symbol lookup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_lookup_dynamic_symbol(name: *const c_char) -> *mut c_void {
    unsafe {
        lock();
        let builtin = builtin_rts_symbol(name);
        if !builtin.is_null() {
            unlock();
            return builtin;
        }
        let mut object = NATIVE_OBJECTS;
        while !object.is_null() {
            if (*object).active {
                let result = dlsym((*object).handle, name);
                if !result.is_null() {
                    unlock();
                    return result;
                }
            }
            object = (*object).next;
        }
        let result = dlsym(null_mut(), name);
        unlock();
        result
    }
}

/// Load a POSIX shared object with real dynamic relocation.
///
/// `dlopen` first resolves all symbols. It retries lazy binding if eager
/// binding fails, as the C RTS does. Its constructors may register foreign
/// exports; those roots belong to this object until logical unload.
///
/// # Safety
///
/// `path` must be a C string. `errmsg` must be null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn loadNativeObj(
    path: *const c_char,
    errmsg: *mut *mut c_char,
) -> *mut c_void {
    unsafe {
        lock();
        if !errmsg.is_null() {
            errmsg.write(null_mut());
        }
        let existing = find_path(path);
        if !existing.is_null() {
            if (*existing).active {
                let handle = (*existing).handle;
                unlock();
                return handle;
            }
            copy_error(
                errmsg,
                c"loadNativeObj: library is pending safe unload".as_ptr(),
            );
            unlock();
            return null_mut();
        }
        let object = stgMallocBytes(size_of::<NativeObject>(), c"native shared object".as_ptr())
            .cast::<NativeObject>();
        object.write(NativeObject {
            path: copy_string(path),
            handle: null_mut(),
            active: false,
            foreign_exports: null_mut(),
            next: null_mut(),
        });
        let mut handle = open_dso(path, object);
        if handle.is_null() {
            let error = dlerror();
            let saved_error = if error.is_null() {
                null_mut()
            } else {
                copy_string(error)
            };
            handle = open_linker_script(saved_error, object);
            if handle.is_null() {
                let retry_error = dlerror();
                copy_error(
                    errmsg,
                    if retry_error.is_null() {
                        saved_error
                    } else {
                        retry_error
                    },
                );
            }
            if !saved_error.is_null() {
                stgFree(saved_error.cast());
            }
        }
        if handle.is_null() {
            free_foreign_exports(object);
            stgFree((*object).path.cast());
            stgFree(object.cast());
            unlock();
            return null_mut();
        }
        (*object).handle = handle;
        (*object).active = true;
        (*object).next = NATIVE_OBJECTS;
        NATIVE_OBJECTS = object;
        unlock();
        handle
    }
}

/// Resolve one symbol in a handle returned by `loadNativeObj`.
///
/// # Safety
///
/// `name` must be a C string and `handle` must remain valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lookupSymbolInNativeObj(
    handle: *mut c_void,
    name: *const c_char,
) -> *mut c_void {
    unsafe {
        lock();
        let result = dlsym(handle, name);
        unlock();
        result
    }
}

/// Mark a shared object unavailable. Keep its code mapped until RTS exit.
///
/// This preserves code that may still appear on a Haskell stack. Its foreign
/// export roots are released immediately, as in the C RTS.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unloadNativeObj(handle: *mut c_void) -> isize {
    unsafe {
        lock();
        let mut object = NATIVE_OBJECTS;
        while !object.is_null() {
            if (*object).active && (*object).handle == handle {
                (*object).active = false;
                free_foreign_exports(object);
                unlock();
                return 1;
            }
            object = (*object).next;
        }
        unlock();
        0
    }
}

/// Release shared objects after all Haskell execution has stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn exitLinker() {
    unsafe {
        ghc_rust_exit_elf_objects();
        lock();
        let mut object = NATIVE_OBJECTS;
        NATIVE_OBJECTS = null_mut();
        while !object.is_null() {
            let next = (*object).next;
            free_foreign_exports(object);
            dlclose((*object).handle);
            stgFree((*object).path.cast());
            stgFree(object.cast());
            object = next;
        }
        unlock();
    }
}

/// Add a shared library, returning an allocated loader error on failure.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn addDLL(path: *const c_char) -> *const c_char {
    let mut error = null_mut();
    let loaded = unsafe { loadNativeObj(path, &raw mut error) };
    if loaded.is_null() { error } else { null_mut() }
}
