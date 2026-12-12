use core::ffi::{c_char, c_int, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;

#[repr(C)]
struct InitFiniList {
    section: *mut c_void,
    priority: u32,
    kind: c_int,
    next: *mut InitFiniList,
}

const _: () = {
    assert!(size_of::<InitFiniList>() == 24);
    assert!(offset_of!(InitFiniList, section) == 0);
    assert!(offset_of!(InitFiniList, priority) == 8);
    assert!(offset_of!(InitFiniList, kind) == 12);
    assert!(offset_of!(InitFiniList, next) == 16);
};

unsafe extern "C" {
    fn stgMallocBytes(size: usize, message: *const core::ffi::c_char) -> *mut c_void;
    fn stgFree(pointer: *mut c_void);
    fn getProgArgv(argc: *mut c_int, argv: *mut *mut *mut c_char);
    fn getProgEnvv(envc: *mut c_int, envv: *mut *mut *mut c_char);
    fn freeProgEnvv(envc: c_int, envv: *mut *mut c_char);
}

core::arch::global_asm!(
    ".hidden ghc_rust_add_init_fini",
    ".hidden ghc_rust_free_init_fini_list",
    ".hidden ghc_rust_sort_init_fini_list",
    ".hidden ghc_rust_run_init_fini",
);

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_add_init_fini(
    head: *mut *mut InitFiniList,
    section: *mut c_void,
    kind: c_int,
    priority: u32,
) {
    unsafe {
        let node = stgMallocBytes(size_of::<InitFiniList>(), c"addInitFini".as_ptr())
            .cast::<InitFiniList>();
        (*node).section = section;
        (*node).kind = kind;
        (*node).priority = priority;
        (*node).next = *head;
        *head = node;
    }
}

/// Sort initializer and finalizer nodes by priority.
///
/// # Safety
///
/// `head` must point to a writable, null-terminated list of valid nodes.
/// The caller must have exclusive access to the list.
/// See Note [Initializers and finalizers (PEi386/ELF)] in InitFini.c.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_sort_init_fini_list(head: *mut *mut InitFiniList, increasing: bool) {
    let mut done = false;
    while !done {
        let mut last = head;
        done = true;
        unsafe {
            while !(*last).is_null() && !(*(*last)).next.is_null() {
                let first = *last;
                let second = (*first).next;
                let flip = if increasing {
                    (*first).priority > (*second).priority
                } else {
                    (*first).priority < (*second).priority
                };
                if flip {
                    (*first).next = (*second).next;
                    (*second).next = first;
                    *last = second;
                    done = false;
                } else {
                    last = &raw mut (*first).next;
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_free_init_fini_list(mut node: *mut InitFiniList) {
    unsafe {
        while !node.is_null() {
            let next = (*node).next;
            stgFree(node.cast());
            node = next;
        }
    }
}

/// Run initializer and finalizer entries in list order.
///
/// Return 1 for an unknown kind and 2 for a null function entry. C reports
/// these errors. Rust releases the list and environment on success.
/// See Note [Initializers and finalizers (PEi386/ELF)] in InitFini.c.
///
/// # Safety
///
/// `head` must point to a writable, null-terminated list. Each section must
/// contain the supplied start and size fields. Array sections must contain
/// complete function pointers. Each non-sentinel entry must use its kind's
/// callback ABI.
/// The caller must keep the sections valid through every callback.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_run_init_fini(
    head: *mut *mut InitFiniList,
    start_offset: usize,
    size_offset: usize,
) -> c_int {
    let mut argc = 0;
    let mut envc = 0;
    let mut argv = ptr::null_mut();
    let mut envv = ptr::null_mut();
    unsafe {
        getProgArgv(&raw mut argc, &raw mut argv);
        getProgEnvv(&raw mut envc, &raw mut envv);
    }
    let mut node = unsafe { *head };
    unsafe {
        while !node.is_null() {
            let kind = (*node).kind;
            if kind < 0 || kind > 5 {
                return 1;
            }
            let section = (*node).section.cast::<u8>();
            let start = section
                .add(start_offset)
                .cast::<*const *const c_void>()
                .read();
            let count = if kind == 0 || kind == 1 {
                1
            } else {
                section.add(size_offset).cast::<usize>().read() / size_of::<*const c_void>()
            };
            if count > 0 && start.is_null() {
                return 2;
            }
            let backwards = kind == 2 || kind == 5;
            for index in 0..count {
                let slot = if backwards { count - 1 - index } else { index };
                let address = start.add(slot).read();
                if kind == 2 || kind == 3 {
                    if address.is_null() || address as usize == usize::MAX {
                        continue;
                    }
                } else if address.is_null() {
                    return 2;
                }
                if kind == 0 || kind == 2 || kind == 4 {
                    let callback: unsafe extern "C" fn(c_int, *mut *mut c_char, *mut *mut c_char) =
                        core::mem::transmute(address);
                    callback(argc, argv, envv);
                } else {
                    let callback: unsafe extern "C" fn() = core::mem::transmute(address);
                    callback();
                }
            }
            node = (*node).next;
        }
        ghc_rust_free_init_fini_list(*head);
        *head = ptr::null_mut();
        freeProgEnvv(envc, envv);
    }
    0
}
