use crate::physical_memory::ghc_rust_physical_memory_bytes;
use core::ffi::{c_char, c_int, c_long, c_void};
use core::mem::{offset_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};

core::arch::global_asm!(
    ".hidden ghc_rust_page_size",
    ".hidden ghc_rust_physical_memory_size",
    ".hidden ghc_rust_physical_memory_bytes",
    ".hidden ghc_rust_processor_count",
    ".hidden ghc_rust_create_thread",
    ".hidden ghc_rust_fork_os",
    ".hidden ghc_rust_free_thread_desc",
);

unsafe extern "C" {
    fn sysconf(name: c_int) -> c_long;
    fn sched_getaffinity(pid: c_int, size: usize, mask: *mut u64) -> c_int;
    fn barf(message: *const c_char, ...) -> !;
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn strlen(text: *const c_char) -> usize;
    fn pthread_create(
        id: *mut usize,
        attr: *const c_void,
        entry: ThreadProc,
        param: *mut c_void,
    ) -> c_int;
    fn pthread_detach(id: usize) -> c_int;
}

// Each cache stores only the query result. Concurrent readers can repeat the
// query. A zero value requests another query on the next call.
static PAGE_SIZE: AtomicUsize = AtomicUsize::new(0);
static PHYSICAL_MEMORY: AtomicU64 = AtomicU64::new(0);
static PROCESSOR_COUNT: AtomicU32 = AtomicU32::new(0);

// Note [Native POSIX resource selectors]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// These values come from the x86-64 GNU/Linux unistd.h selectors.
// Configure limits the Rust RTS to this target.
const SC_PAGESIZE: c_int = 30;
const SC_NPROCESSORS_ONLN: c_int = 84;

#[unsafe(no_mangle)]
pub extern "C" fn getPageSize() -> usize {
    let size = ghc_rust_page_size(SC_PAGESIZE);
    if size == -1 {
        unsafe { barf(c"getPageSize: cannot get page size".as_ptr()) }
    }
    size as usize
}

#[unsafe(no_mangle)]
pub extern "C" fn getNumberOfProcessors() -> u32 {
    #[cfg(ghc_rts_threaded)]
    {
        unsafe { ghc_rust_processor_count(SC_NPROCESSORS_ONLN, sched_getaffinity) }
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        1
    }
}

/// Return the system page size, or -1 for the fatal error path in OSMem.c.
#[unsafe(no_mangle)]
extern "C" fn ghc_rust_page_size(page_size: c_int) -> c_long {
    let cached = PAGE_SIZE.load(Relaxed);
    if cached != 0 {
        return cached as c_long;
    }
    let size = unsafe { sysconf(page_size) };
    if size != -1 {
        PAGE_SIZE.store(size as usize, Relaxed);
    }
    size
}

/// Query the page size before asking for the number of physical pages.
///
/// # Safety
///
/// `bytes` must point to a writable RTS word.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_physical_memory_size(physical_pages: c_int, bytes: *mut u64) -> bool {
    let mut size = PHYSICAL_MEMORY.load(Relaxed);
    if size == 0 {
        let page_size = getPageSize();
        let pages = unsafe { sysconf(physical_pages) };
        if pages == -1 {
            return false;
        }
        size = ghc_rust_physical_memory_bytes(pages as u64, page_size as u64);
        PHYSICAL_MEMORY.store(size, Relaxed);
    }
    unsafe { bytes.write(size) };
    true
}

/// Count CPUs in the calling thread's current affinity mask. Cache only the
/// system-wide fallback because the thread can change its mask.
///
/// # Safety
///
/// C checks the native cpu_set_t layout and supplies sched_getaffinity.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_processor_count(
    online: c_int,
    affinity: unsafe extern "C" fn(c_int, usize, *mut u64) -> c_int,
) -> u32 {
    let cached = PROCESSOR_COUNT.load(Relaxed);
    if cached != 0 {
        return cached;
    }
    let mut mask = [0u64; 16];
    if unsafe { affinity(0, size_of::<[u64; 16]>(), mask.as_mut_ptr()) } == 0 {
        return mask.iter().map(|word| word.count_ones()).sum();
    }
    let count = unsafe { sysconf(online) } as u32;
    PROCESSOR_COUNT.store(count, Relaxed);
    count
}

type ThreadProc = unsafe extern "C" fn(*mut c_void) -> *mut c_void;

#[repr(C)]
struct ThreadDesc {
    start: ThreadProc,
    param: *mut c_void,
    name: *mut c_char,
}

const _: () = {
    assert!(size_of::<ThreadDesc>() == 24);
    assert!(offset_of!(ThreadDesc, param) == 8);
    assert!(offset_of!(ThreadDesc, name) == 16);
};

// Note [POSIX thread entry]
// ~~~~~~~~~~~~~~~~~~~~~~~~~
// The child starts in C. A thread can call pthread_exit from the start
// routine, so the parent must not put a Rust frame below that routine.
// On success the child owns the descriptor. It can free the descriptor
// before pthread_create returns to the parent.
unsafe fn spawn(id: *mut usize, entry: ThreadProc, param: *mut c_void, detached: bool) -> c_int {
    unsafe {
        let status = pthread_create(id, ptr::null(), entry, param);
        if status == 0 && detached {
            pthread_detach(id.read());
        }
        status
    }
}

/// Start a named RTS thread. Release its descriptor if creation fails.
///
/// # Safety
///
/// `id` is writable and `name` points to a terminated string. The start
/// routine and parameter must remain valid until the C trampoline runs.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_create_thread(
    id: *mut usize,
    name: *const c_char,
    start: ThreadProc,
    param: *mut c_void,
    trampoline: ThreadProc,
    detached: bool,
) -> c_int {
    let label = c"createAttachedOSThread".as_ptr();
    unsafe {
        let desc = stgMallocBytes(size_of::<ThreadDesc>(), label).cast::<ThreadDesc>();
        let len = strlen(name) + 1;
        let copy = stgMallocBytes(len, label).cast::<c_char>();
        ptr::copy_nonoverlapping(name, copy, len);
        desc.write(ThreadDesc {
            start,
            param,
            name: copy,
        });
        let status = spawn(id, trampoline, desc.cast(), detached);
        if status != 0 {
            ghc_rust_free_thread_desc(desc);
        }
        status
    }
}

/// Run the forkOS wrapper on a detached pthread.
///
/// # Safety
///
/// The wrapper must own the stable pointer on successful creation.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_fork_os(entry: ThreadProc, stable: *mut c_void) -> c_int {
    let mut id = 0;
    unsafe { spawn(&raw mut id, entry, stable, true) }
}

/// Release a descriptor after the child takes its arguments or creation fails.
///
/// # Safety
///
/// The caller owns `desc` and its name. No other thread can still use them.
#[unsafe(no_mangle)]
unsafe extern "C" fn ghc_rust_free_thread_desc(desc: *mut ThreadDesc) {
    unsafe {
        stgFree((*desc).name.cast());
        stgFree(desc.cast());
    }
}
