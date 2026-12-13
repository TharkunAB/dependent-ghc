// Note [Shared unique globals]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Compiler code accesses these symbols by address. It uses atomic
// operations for the counter. Keep one writable definition in the RTS.
use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

#[unsafe(export_name = "ghc_unique_counter64")]
pub static mut GHC_UNIQUE_COUNTER64: u64 = 0;

#[unsafe(export_name = "ghc_unique_inc")]
pub static mut GHC_UNIQUE_INC: isize = 1;

// Note [Shared stable pointer store]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Libraries can load several copies into one process. Keep their stable
// pointers in the RTS. An atomic exchange selects the first stored handle.
// Shutdown runs after library users stop, so it can release each handle once.
static STORE: [AtomicPtr<c_void>; 12] = [const { AtomicPtr::new(ptr::null_mut()) }; 12];

unsafe extern "C" {
    fn freeStablePtr(handle: *mut c_void);
}

#[unsafe(no_mangle)]
extern "C" fn initGlobalStore() {
    for slot in &STORE {
        slot.store(ptr::null_mut(), Ordering::Relaxed);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn exitGlobalStore() {
    for slot in &STORE {
        let handle = slot.swap(ptr::null_mut(), Ordering::AcqRel);
        if !handle.is_null() {
            unsafe { freeStablePtr(handle) };
        }
    }
}

fn get_or_set(index: usize, handle: *mut c_void) -> *mut c_void {
    let slot = &STORE[index];
    let current = slot.load(Ordering::Acquire);
    if !current.is_null() {
        return current;
    }
    match slot.compare_exchange(ptr::null_mut(), handle, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => handle,
        Err(existing) => existing,
    }
}

macro_rules! store_accessor {
    ($name:ident, $index:expr) => {
        #[unsafe(no_mangle)]
        extern "C" fn $name(handle: *mut c_void) -> *mut c_void {
            get_or_set($index, handle)
        }
    };
}

store_accessor!(getOrSetGHCConcSignalSignalHandlerStore, 0);
store_accessor!(getOrSetGHCConcWindowsPendingDelaysStore, 1);
store_accessor!(getOrSetGHCConcWindowsIOManagerThreadStore, 2);
store_accessor!(getOrSetGHCConcWindowsProddingStore, 3);
store_accessor!(getOrSetSystemEventThreadEventManagerStore, 4);
store_accessor!(getOrSetSystemEventThreadIOManagerThreadStore, 5);
store_accessor!(getOrSetSystemTimerThreadEventManagerStore, 6);
store_accessor!(getOrSetSystemTimerThreadIOManagerThreadStore, 7);
store_accessor!(getOrSetLibHSghcFastStringTable, 8);
store_accessor!(getOrSetLibHSghcGlobalHasPprDebug, 9);
store_accessor!(getOrSetLibHSghcGlobalHasNoDebugOutput, 10);
store_accessor!(getOrSetLibHSghcGlobalHasNoStateHack, 11);
