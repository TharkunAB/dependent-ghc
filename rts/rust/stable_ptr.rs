use core::ffi::{c_char, c_int, c_void};
use core::mem::{align_of, size_of};
use core::ptr::{copy_nonoverlapping, null_mut};
use core::sync::atomic::{
    AtomicBool, AtomicPtr,
    Ordering::{Acquire, Relaxed, Release},
};

type Entry = *mut c_void;

const _: () = {
    assert!(size_of::<AtomicPtr<c_void>>() == size_of::<Entry>());
    assert!(align_of::<AtomicPtr<c_void>>() == align_of::<Entry>());
};

// The common object is also linked when C retains its TSAN-instrumented path.
core::arch::global_asm!(
    ".hidden ghc_rust_init_stable_ptr_table",
    ".hidden ghc_rust_exit_stable_ptr_table",
    ".hidden ghc_rust_take_stable_ptr",
    ".hidden ghc_rust_release_stable_ptr",
    ".hidden ghc_rust_grow_stable_ptr_table",
    ".hidden ghc_rust_free_old_stable_ptr_tables",
);

unsafe extern "C" {
    fn stgMallocBytes(size: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(allocation: *mut c_void);
    fn pthread_mutex_init(mutex: *mut c_void, attr: *const c_void) -> c_int;
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_destroy(mutex: *mut c_void) -> c_int;
    fn barf(format: *const c_char, ...) -> !;
}

// Note [Native stable pointer table]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A public handle is an entry index plus one. The table can grow without
// changing handles. Keep old arrays until collection stops concurrent readers.
// The mutex protects the free list, table size, and GC root traversal.
#[unsafe(no_mangle)]
static mut stable_ptr_table: *mut Entry = null_mut();
static mut FREE_HEAD: *mut Entry = null_mut();
static mut TABLE_SIZE: usize = 0;

// On this GNU/Linux x86-64 host, pthread_mutex_t is 40 bytes at alignment 8.
// Keep this symbol available to the native fork path.
#[repr(C, align(8))]
struct NativeMutex([u8; 40]);

const _: () = {
    assert!(size_of::<NativeMutex>() == 40);
    assert!(align_of::<NativeMutex>() == 8);
};

#[unsafe(no_mangle)]
static mut stable_ptr_mutex: NativeMutex = NativeMutex([0; 40]);

static INITIALIZING: AtomicBool = AtomicBool::new(false);
static INITIALIZED: AtomicBool = AtomicBool::new(false);

fn init_lock() {
    while INITIALIZING
        .compare_exchange(false, true, Acquire, Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
    }
}

fn init_unlock() {
    INITIALIZING.store(false, Release);
}

/// Initialize the table once before the runtime starts using handles.
#[unsafe(no_mangle)]
unsafe extern "C" fn initStablePtrTable() {
    if INITIALIZED.load(Acquire) {
        return;
    }
    init_lock();
    if !INITIALIZED.load(Relaxed) {
        unsafe {
            ghc_rust_init_stable_ptr_table(&raw mut stable_ptr_table, &raw mut FREE_HEAD, 64);
            TABLE_SIZE = 64;
            if pthread_mutex_init((&raw mut stable_ptr_mutex).cast(), core::ptr::null()) != 0 {
                barf(c"initStablePtrTable: mutex initialization failed".as_ptr());
            }
        }
        INITIALIZED.store(true, Release);
    }
    init_unlock();
}

/// Release every table version after all handle users have stopped.
#[unsafe(no_mangle)]
unsafe extern "C" fn exitStablePtrTable() {
    init_lock();
    if INITIALIZED.load(Relaxed) {
        unsafe {
            ghc_rust_exit_stable_ptr_table(&raw mut stable_ptr_table, &raw mut FREE_HEAD);
            TABLE_SIZE = 0;
            pthread_mutex_destroy((&raw mut stable_ptr_mutex).cast());
        }
        INITIALIZED.store(false, Release);
    }
    init_unlock();
}

/// Hold the table mutex during updates or root traversal.
#[unsafe(no_mangle)]
unsafe extern "C" fn stablePtrLock() {
    unsafe {
        initStablePtrTable();
        if pthread_mutex_lock((&raw mut stable_ptr_mutex).cast()) != 0 {
            barf(c"stablePtrLock: mutex lock failed".as_ptr());
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn stablePtrUnlock() {
    unsafe {
        if pthread_mutex_unlock((&raw mut stable_ptr_mutex).cast()) != 0 {
            barf(c"stablePtrUnlock: mutex unlock failed".as_ptr());
        }
    }
}

/// Release a handle while the caller holds the stable pointer mutex.
#[unsafe(no_mangle)]
unsafe extern "C" fn freeStablePtrUnsafe(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    let index = handle.addr() - 1;
    unsafe {
        if index >= TABLE_SIZE {
            barf(c"freeStablePtrUnsafe: invalid stable pointer".as_ptr());
        }
        let table = AtomicPtr::from_ptr(&raw mut stable_ptr_table).load(Acquire);
        ghc_rust_release_stable_ptr(&raw mut FREE_HEAD, table.add(index));
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn freeStablePtr(handle: *mut c_void) {
    unsafe {
        stablePtrLock();
        freeStablePtrUnsafe(handle);
        stablePtrUnlock();
    }
}

/// Allocate a handle and publish its Haskell closure with release order.
#[unsafe(no_mangle)]
unsafe extern "C" fn getStablePtr(closure: Entry) -> *mut c_void {
    unsafe {
        stablePtrLock();
        if FREE_HEAD.is_null() {
            let old = TABLE_SIZE;
            if old > u32::MAX as usize / 2 || old > usize::MAX / (2 * size_of::<Entry>()) {
                barf(c"getStablePtr: stable pointer table is too large".as_ptr());
            }
            ghc_rust_grow_stable_ptr_table(&raw mut stable_ptr_table, &raw mut FREE_HEAD, old);
            TABLE_SIZE = 2 * old;
        }
        let table = AtomicPtr::from_ptr(&raw mut stable_ptr_table).load(Acquire);
        let index = ghc_rust_take_stable_ptr(table, &raw mut FREE_HEAD, closure);
        stablePtrUnlock();
        (index + 1) as *mut c_void
    }
}

/// Read a handle without taking the table mutex.
#[unsafe(no_mangle)]
unsafe extern "C" fn deRefStablePtr(handle: *mut c_void) -> Entry {
    if handle.is_null() {
        return null_mut();
    }
    unsafe {
        let table = AtomicPtr::from_ptr(&raw mut stable_ptr_table).load(Acquire);
        AtomicPtr::from_ptr(table.add(handle.addr() - 1)).load(Acquire)
    }
}

type RootVisitor = unsafe extern "C" fn(*mut c_void, *mut *mut c_void);

/// Visit live roots while the collector holds the table mutex.
#[unsafe(no_mangle)]
unsafe extern "C" fn markStablePtrTable(visit: RootVisitor, user: *mut c_void) {
    unsafe {
        ghc_rust_free_old_stable_ptr_tables();
        ghc_rust_visit_stable_ptrs(stable_ptr_table, TABLE_SIZE, Some(visit), user);
    }
}

/// Visit live roots without reclaiming old arrays during compaction.
#[unsafe(no_mangle)]
unsafe extern "C" fn threadStablePtrTable(visit: RootVisitor, user: *mut c_void) {
    unsafe { ghc_rust_visit_stable_ptrs(stable_ptr_table, TABLE_SIZE, Some(visit), user) };
}

// See Note [Enlarging the stable pointer table] in StablePtr.c.
static mut RETIRED: [*mut Entry; usize::BITS as usize] = [null_mut(); usize::BITS as usize];
static mut RETIRED_COUNT: usize = 0;

/// Allocate the first table before the RTS publishes any handles.
/// C serializes initialization and passes a nonzero initialized capacity.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_init_stable_ptr_table(
    table: *mut *mut Entry,
    head: *mut *mut Entry,
    count: usize,
) {
    unsafe {
        let first = stgMallocBytes(count * size_of::<Entry>(), c"initStablePtrTable".as_ptr())
            .cast::<Entry>();
        link_free_entries(first, count);
        head.write(first);
        AtomicPtr::from_ptr(table).store(first, Release);
    }
}

/// Release all table versions after shutdown stops table users.
/// The current table may be null.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_exit_stable_ptr_table(
    table: *mut *mut Entry,
    head: *mut *mut Entry,
) {
    unsafe {
        let active = AtomicPtr::from_ptr(table);
        let current = active.load(Relaxed);
        if !current.is_null() {
            stgFree(current.cast());
        }
        active.store(null_mut(), Relaxed);
        head.write(null_mut());
        ghc_rust_free_old_stable_ptr_tables();
    }
}

/// Double the full table and retain its previous storage until collection.
/// C holds the table mutex. It checks capacity overflow before this call.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_grow_stable_ptr_table(
    table: *mut *mut Entry,
    head: *mut *mut Entry,
    old_count: usize,
) {
    unsafe {
        let active = AtomicPtr::from_ptr(table);
        let old = active.load(Relaxed);
        let new = stgMallocBytes(
            2 * old_count * size_of::<Entry>(),
            c"enlargeStablePtrTable".as_ptr(),
        )
        .cast::<Entry>();
        copy_nonoverlapping(old, new, old_count);
        let tail = new.add(old_count);
        link_free_entries(tail, old_count);
        head.write(tail);

        // Each outstanding retirement corresponds to a doubling. The checked
        // capacity therefore bounds the index by the number of word bits.
        (&raw mut RETIRED)
            .cast::<*mut Entry>()
            .add(RETIRED_COUNT)
            .write(old);
        RETIRED_COUNT += 1;

        // Keep the previous storage valid for readers that loaded its base.
        active.store(new, Release);
    }
}

/// Reclaim retired storage after C stops readers, during mark or shutdown.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_free_old_stable_ptr_tables() {
    unsafe {
        let tables = (&raw const RETIRED).cast::<*mut Entry>();
        for index in 0..RETIRED_COUNT {
            stgFree(tables.add(index).read().cast());
        }
        RETIRED_COUNT = 0;
    }
}

/// Link a new range of table entries in index order. None has a live handle.
unsafe fn link_free_entries(table: *mut Entry, count: usize) {
    let mut next = null_mut();
    for index in (0..count).rev() {
        let slot = unsafe { table.add(index) };
        unsafe { slot.write(next) };
        next = slot.cast();
    }
}

/// Take the head slot and publish its value for acquire loads in deRefStablePtr.
/// C holds the table mutex and supplies a nonempty free list in this table.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_take_stable_ptr(
    table: *mut Entry,
    head: *mut *mut Entry,
    value: Entry,
) -> usize {
    unsafe {
        let slot = head.read();
        head.write(slot.read().cast());
        AtomicPtr::from_ptr(slot).store(value, Release);
        slot.offset_from_unsigned(table)
    }
}

/// Return a live slot to the free list. C holds the table mutex.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_release_stable_ptr(
    head: *mut *mut Entry,
    slot: *mut Entry,
) {
    unsafe {
        AtomicPtr::from_ptr(slot).store(head.read().cast(), Relaxed);
        head.write(slot);
    }
}

/// Visit live entries in table order. See Note [Stable pointer root slots] in StablePtr.c.
///
/// # Safety
///
/// The caller keeps the table stable during the scan. For a nonzero count,
/// the table contains that many initialized, pointer-sized entries. The
/// caller supplies a valid callback if the table contains live entries.
/// The collector may update the pointer in each slot passed to its callback.
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn ghc_rust_visit_stable_ptrs(
    table: *mut *mut c_void,
    count: usize,
    visit: Option<unsafe extern "C" fn(*mut c_void, *mut *mut c_void)>,
    user: *mut c_void,
) {
    let bytes = count * size_of::<*mut c_void>();
    for index in 0..count {
        let slot = unsafe { table.add(index) };
        let root = unsafe { slot.read() };
        if !root.is_null() && root.addr().wrapping_sub(table.addr()) >= bytes {
            unsafe { visit.unwrap_unchecked()(user, slot) };
        }
    }
}
