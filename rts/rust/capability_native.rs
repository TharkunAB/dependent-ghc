#![no_std]

#[cfg(ghc_rts_threaded)]
use core::ffi::c_int;
use core::ffi::{c_char, c_void};
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, Ordering};

include!(env!("CAPABILITY_NATIVE_LAYOUT_RS"));

const _: () = assert!(CAPABILITY_ALIGNMENT_VALUE == 64);
const _: () = assert!(CAPABILITY_BYTES % CAPABILITY_ALIGNMENT_VALUE == 0);

#[repr(C, align(64))]
pub struct NativeCapability([u8; CAPABILITY_BYTES]);

#[unsafe(no_mangle)]
pub static mut MainCapability: NativeCapability = NativeCapability([0; CAPABILITY_BYTES]);
#[unsafe(no_mangle)]
pub static mut n_capabilities: u32 = 0;
#[unsafe(no_mangle)]
pub static mut enabled_capabilities: u32 = 0;
#[unsafe(no_mangle)]
pub static mut max_n_capabilities: u32 = MAX_CAPABILITIES_VALUE as u32;
#[unsafe(no_mangle)]
pub static mut capabilities: *mut *mut u8 = null_mut();
#[unsafe(no_mangle)]
pub static mut n_numa_nodes: u32 = 0;
#[unsafe(no_mangle)]
pub static mut numa_map: [u32; MAX_NUMA_NODES_VALUE] = [0; MAX_NUMA_NODES_VALUE];
#[unsafe(no_mangle)]
pub static mut pending_sync: *mut c_void = null_mut();

unsafe extern "C" {
    static RtsFlags: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_END_STM_WATCH_QUEUE_closure: u8;
    static stg_END_STM_CHUNK_LIST_closure: u8;
    static stg_NO_TREC_closure: u8;
    static __stg_EAGER_BLACKHOLE_info: u8;
    static __stg_gc_enter_1: u8;
    static __stg_gc_fun: u8;
    #[cfg(ghc_rts_profiling)]
    static CCS_SYSTEM: u8;
    fn stgMallocBytes(bytes: usize, label: *const c_char) -> *mut c_void;
    fn stgMallocAlignedBytes(bytes: usize, alignment: usize, label: *const c_char) -> *mut c_void;
    fn getNumberOfProcessors() -> u32;
    fn allocCapabilityIOManager(cap: *mut u8) -> *mut c_void;
    fn initCapabilityIOManager(manager: *mut c_void);
    fn barf(format: *const c_char, ...) -> !;
    #[cfg(ghc_rts_threaded)]
    fn allocSparkPool() -> *mut c_void;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_init(mutex: *mut c_void, attributes: *const c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_trylock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn releaseCapability_(cap: *mut u8, always_wakeup: bool);
    #[cfg(ghc_rts_threaded)]
    fn getMyTask() -> *mut c_void;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) };
}

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { read((&raw const RtsFlags).cast(), offset) }
}

// Note [Native capability startup]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Capability 0 uses MainCapability when the RTS starts with one capability.
// Other capabilities use cache-line-aligned storage. Each capability owns
// its mutable-list arrays, spark pool, I/O manager, and scheduler lock.
// Storage initialization assigns nurseries after capability startup.

unsafe fn init_capability(cap: *mut u8, number: u32) {
    unsafe {
        write_bytes(cap, 0, CAPABILITY_BYTES);
        write(cap, CAP_NO, number);
        write(cap, CAP_NODE, 0u32);
        let queue_end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        write(cap, CAP_RUN_QUEUE_HD, queue_end);
        write(cap, CAP_RUN_QUEUE_TL, queue_end);

        #[cfg(ghc_rts_threaded)]
        {
            if pthread_mutex_init(cap.add(CAP_LOCK).cast(), core::ptr::null()) != 0 {
                barf(c"capability mutex initialization failed".as_ptr());
            }
            write(cap, CAP_INBOX, queue_end);
            write(cap, CAP_SPARKS, allocSparkPool());
        }

        let manager = allocCapabilityIOManager(cap);
        write(cap, CAP_IOMGR, manager);
        initCapabilityIOManager(manager);

        write(
            cap,
            CAP_F_EAGER_BLACKHOLE,
            (&raw const __stg_EAGER_BLACKHOLE_info).addr(),
        );
        write(
            cap,
            CAP_F_GC_ENTER,
            (&raw const __stg_gc_enter_1).cast_mut(),
        );
        write(cap, CAP_F_GC_FUN, (&raw const __stg_gc_fun).cast_mut());

        let generations = flag::<u32>(FLAGS_GENERATIONS) as usize;
        if generations == 0 || generations > 64 {
            barf(c"initCapability: invalid generation count".as_ptr());
        }
        let Some(bytes) = generations.checked_mul(core::mem::size_of::<*mut u8>()) else {
            barf(c"initCapability: mutable-list size overflow".as_ptr());
        };
        let lists = stgMallocBytes(bytes, c"capability mutable lists".as_ptr()).cast::<u8>();
        let saved = stgMallocBytes(bytes, c"capability saved mutable lists".as_ptr()).cast::<u8>();
        write_bytes(lists, 0, bytes);
        write_bytes(saved, 0, bytes);
        write(cap, CAP_MUT_LISTS, lists);
        write(cap, CAP_SAVED_MUT_LISTS, saved);
        write(cap, CAP_CURRENT_SEGMENTS, null_mut::<u8>());

        write(
            cap,
            CAP_FREE_TVAR_WATCH_QUEUE,
            (&raw const stg_END_STM_WATCH_QUEUE_closure).cast_mut(),
        );
        write(
            cap,
            CAP_FREE_TREC_CHUNKS,
            (&raw const stg_END_STM_CHUNK_LIST_closure).cast_mut(),
        );
        write(
            cap,
            CAP_FREE_TREC_HEADERS,
            (&raw const stg_NO_TREC_closure).cast_mut(),
        );
        #[cfg(ghc_rts_profiling)]
        write(cap, CAP_REG_CCCS, (&raw const CCS_SYSTEM).cast_mut());
    }
}

/// Add initialized capabilities to the fixed pointer table.
///
/// # Safety
///
/// `capabilities` must have room for `to` entries.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn moreCapabilities(from: u32, to: u32) {
    unsafe {
        if from > to || to > max_n_capabilities || n_numa_nodes != 1 {
            barf(c"moreCapabilities: invalid native capability range".as_ptr());
        }
        if to == 1 {
            let main = (&raw mut MainCapability).cast::<u8>();
            capabilities.write(main);
            init_capability(main, 0);
        } else {
            for index in from..to {
                let cap = stgMallocAlignedBytes(
                    CAPABILITY_BYTES,
                    CAPABILITY_ALIGNMENT_VALUE,
                    c"native capability".as_ptr(),
                )
                .cast::<u8>();
                capabilities.add(index as usize).write(cap);
                init_capability(cap, index);
            }
        }
    }
}

/// Initialize the native capability table before storage startup.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn initCapabilities() {
    unsafe {
        if flag::<bool>(FLAGS_NUMA) {
            barf(c"native capabilities: NUMA is not implemented".as_ptr());
        }
        n_numa_nodes = 1;
        (&raw mut numa_map).write([0; MAX_NUMA_NODES_VALUE]);
        #[cfg(ghc_rts_threaded)]
        {
            let requested = flag::<u32>(FLAGS_CAPABILITIES);
            if requested == 0 {
                barf(c"initCapabilities: zero capabilities".as_ptr());
            }
            max_n_capabilities = max_n_capabilities
                .max(getNumberOfProcessors())
                .max(requested);
            capabilities = stgMallocBytes(
                max_n_capabilities as usize * core::mem::size_of::<*mut u8>(),
                c"native capability table".as_ptr(),
            )
            .cast();
            n_capabilities = 0;
            moreCapabilities(0, requested);
            n_capabilities = requested;
        }
        #[cfg(not(ghc_rts_threaded))]
        {
            n_capabilities = 1;
            capabilities = stgMallocBytes(
                core::mem::size_of::<*mut u8>(),
                c"native capability table".as_ptr(),
            )
            .cast();
            moreCapabilities(0, 1);
        }
        enabled_capabilities = n_capabilities;
    }
}

/// Return the capability at a stable table index.
///
/// # Safety
///
/// `index` must be less than `n_capabilities`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_get_capability(index: u32) -> *mut u8 {
    unsafe { capabilities.add(index as usize).read() }
}

/// Return the current task's capability.
///
/// # Safety
///
/// The calling thread must own a bound task in the threaded RTS.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_unsafeGetMyCapability() -> *mut u8 {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        let task = getMyTask().cast::<u8>();
        read(task, TASK_CAP)
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        (&raw mut MainCapability).cast()
    }
}

/// Request a context switch on every active capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn contextSwitchAllCapabilities() {
    unsafe {
        let count = AtomicU32::from_ptr(&raw mut n_capabilities).load(Ordering::Relaxed);
        for index in 0..count {
            let cap = capabilities.add(index as usize).read();
            AtomicPtr::<u8>::from_ptr(cap.add(CAP_HP_LIM).cast())
                .store(null_mut(), Ordering::Relaxed);
            AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast()).store(1, Ordering::Relaxed);
        }
    }
}

/// Interrupt every active capability.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn interruptAllCapabilities() {
    unsafe {
        let count = AtomicU32::from_ptr(&raw mut n_capabilities).load(Ordering::Relaxed);
        for index in 0..count {
            let cap = capabilities.add(index as usize).read();
            AtomicPtr::<u8>::from_ptr(cap.add(CAP_HP_LIM).cast())
                .store(null_mut(), Ordering::Relaxed);
            AtomicI32::from_ptr(cap.add(CAP_INTERRUPT).cast()).store(1, Ordering::Relaxed);
        }
    }
}

/// Wake an idle capability so the RTS can handle pending work.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prodCapability(cap: *mut u8) {
    unsafe {
        let mutex = cap.add(CAP_LOCK).cast();
        if pthread_mutex_lock(mutex) != 0 {
            barf(c"prodCapability: mutex lock failed".as_ptr());
        }
        if AtomicPtr::<u8>::from_ptr(cap.add(CAP_RUNNING_TASK).cast())
            .load(Ordering::Relaxed)
            .is_null()
        {
            releaseCapability_(cap, true);
        }
        if pthread_mutex_unlock(mutex) != 0 {
            barf(c"prodCapability: mutex unlock failed".as_ptr());
        }
    }
}

/// Wake capability zero when every capability might be idle.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn prodOneCapability() {
    unsafe {
        prodCapability(capabilities.read());
    }
}

/// Acquire a free capability without waiting.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn tryGrabCapability(cap: *mut u8, task: *mut u8) -> bool {
    unsafe {
        let running = AtomicPtr::<u8>::from_ptr(cap.add(CAP_RUNNING_TASK).cast());
        if !running.load(Ordering::Relaxed).is_null() {
            return false;
        }
        let mutex = cap.add(CAP_LOCK).cast();
        if pthread_mutex_trylock(mutex) != 0 {
            return false;
        }
        let free = running.load(Ordering::Relaxed).is_null();
        if free {
            write(task, TASK_CAP, cap);
            running.store(task, Ordering::Relaxed);
        }
        if pthread_mutex_unlock(mutex) != 0 {
            barf(c"tryGrabCapability: mutex unlock failed".as_ptr());
        }
        free
    }
}
