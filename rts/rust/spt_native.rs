use core::ffi::{c_char, c_int, c_void};
use core::hint::spin_loop;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

static TABLE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static TABLE_LOCK: AtomicBool = AtomicBool::new(false);

type Hash = unsafe extern "C" fn(*const c_void, usize) -> c_int;
type Compare = unsafe extern "C" fn(usize, usize) -> c_int;

unsafe extern "C" {
    fn allocHashTable() -> *mut c_void;
    fn freeHashTable(table: *mut c_void, free: Option<unsafe extern "C" fn(*mut c_void)>);
    fn keyCountHashTable(table: *mut c_void) -> c_int;
    fn keysHashTable(table: *mut c_void, keys: *mut usize, count: c_int) -> c_int;
    fn hashWord(table: *const c_void, key: usize) -> c_int;
    fn insertHashTable_(table: *mut c_void, key: usize, entry: *const c_void, hash: Hash);
    fn lookupHashTable_(
        table: *const c_void,
        key: usize,
        hash: Hash,
        compare: Compare,
    ) -> *mut c_void;
    fn removeHashTable_(
        table: *mut c_void,
        key: usize,
        entry: *const c_void,
        hash: Hash,
        compare: Compare,
    ) -> *mut c_void;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgFree(ptr: *mut c_void);
    fn getStablePtr(closure: *mut c_void) -> *mut c_void;
    fn deRefStablePtr(handle: *mut c_void) -> *mut c_void;
    fn freeStablePtr(handle: *mut c_void);
}

fn lock_table() {
    while TABLE_LOCK
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        spin_loop();
    }
}

fn unlock_table() {
    TABLE_LOCK.store(false, Ordering::Release);
}

unsafe extern "C" fn hash_fingerprint(table: *const c_void, key: usize) -> c_int {
    unsafe { hashWord(table, (key as *const u64).add(1).read() as usize) }
}

unsafe extern "C" fn compare_fingerprint(first: usize, second: usize) -> c_int {
    unsafe {
        let a = first as *const u64;
        let b = second as *const u64;
        (a.read() == b.read() && a.add(1).read() == b.add(1).read()) as c_int
    }
}

unsafe extern "C" fn free_entry(entry: *mut c_void) {
    unsafe {
        freeStablePtr(entry.cast::<*mut c_void>().read());
        stgFree(entry);
    }
}

// Note [Static pointer table ownership]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The caller keeps each fingerprint key alive. The table owns each allocated
// stable-pointer cell. A lookup reads the stable pointer under the table lock.

#[unsafe(no_mangle)]
unsafe extern "C" fn hs_spt_insert_stableptr(key: *const u64, entry: *mut *mut c_void) {
    lock_table();
    unsafe {
        let mut table = TABLE.load(Ordering::Relaxed);
        if table.is_null() {
            table = allocHashTable();
            TABLE.store(table, Ordering::Relaxed);
        }
        insertHashTable_(table, key as usize, entry.cast(), hash_fingerprint);
    }
    unlock_table();
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hs_spt_insert(key: *const u64, closure: *mut c_void) {
    unsafe {
        let entry = stgMallocBytes(size_of::<*mut c_void>(), c"hs_spt_insert: entry".as_ptr())
            .cast::<*mut c_void>();
        entry.write(getStablePtr(closure));
        hs_spt_insert_stableptr(key, entry);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hs_spt_remove(key: *const u64) {
    lock_table();
    let entry = unsafe {
        let table = TABLE.load(Ordering::Relaxed);
        if table.is_null() {
            ptr::null_mut()
        } else {
            removeHashTable_(
                table,
                key as usize,
                ptr::null(),
                hash_fingerprint,
                compare_fingerprint,
            )
        }
    };
    unlock_table();
    if !entry.is_null() {
        unsafe { free_entry(entry) };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hs_spt_lookup(key: *const u64) -> *mut c_void {
    lock_table();
    let closure = unsafe {
        let table = TABLE.load(Ordering::Relaxed);
        if table.is_null() {
            ptr::null_mut()
        } else {
            let entry =
                lookupHashTable_(table, key as usize, hash_fingerprint, compare_fingerprint);
            if entry.is_null() {
                ptr::null_mut()
            } else {
                deRefStablePtr(entry.cast::<*mut c_void>().read())
            }
        }
    };
    unlock_table();
    closure
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hs_spt_keys(keys: *mut *mut c_void, capacity: c_int) -> c_int {
    lock_table();
    let count = unsafe {
        let table = TABLE.load(Ordering::Relaxed);
        if table.is_null() {
            0
        } else {
            keysHashTable(table, keys.cast(), capacity)
        }
    };
    unlock_table();
    count
}

#[unsafe(no_mangle)]
extern "C" fn hs_spt_key_count() -> c_int {
    lock_table();
    let count = unsafe {
        let table = TABLE.load(Ordering::Relaxed);
        if table.is_null() {
            0
        } else {
            keyCountHashTable(table)
        }
    };
    unlock_table();
    count
}

#[unsafe(no_mangle)]
unsafe extern "C" fn exitStaticPtrTable() {
    lock_table();
    let table = TABLE.swap(ptr::null_mut(), Ordering::Relaxed);
    unlock_table();
    if !table.is_null() {
        unsafe { freeHashTable(table, Some(free_entry)) };
    }
}
