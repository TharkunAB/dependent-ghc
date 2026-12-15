#![no_std]

use core::ffi::{c_char, c_void};
#[cfg(ghc_rts_threaded)]
use core::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

include!(env!("SPARK_NATIVE_LAYOUT_RS"));

#[cfg(ghc_rts_threaded)]
unsafe extern "C" {
    static RtsFlags: u8;
    static mut ghc_hs_iface: *mut u8;
    static closure_flags: [u16; 66];
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    fn newWSDeque(size: u32) -> *mut c_void;
    fn freeWSDeque(pool: *mut c_void);
    fn pushWSDeque(pool: *mut c_void, spark: *mut c_void) -> bool;
    fn createIOThread(cap: *mut c_void, words: usize, action: *mut c_void) -> *mut c_void;
    fn setThreadLabel(cap: *mut c_void, tso: *mut c_void, label: *const c_char);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn stmPreGCHook(cap: *mut c_void);
}

#[cfg(ghc_rts_threaded)]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

/// Allocate the spark deque for a capability.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn allocSparkPool() -> *mut c_void {
    unsafe { newWSDeque(read::<u32>(&raw const RtsFlags, FLAGS_MAX_LOCAL_SPARKS)) }
}

/// Release a spark deque after its capability stops.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn freeSparkPool(pool: *mut c_void) {
    unsafe { freeWSDeque(pool) }
}

/// Add a spark evaluator to the capability run queue.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn createSparkThread(cap: *mut c_void) {
    unsafe {
        let stack_words = read::<u32>(&raw const RtsFlags, FLAGS_INITIAL_STACK) as usize;
        let action: *mut c_void = read(ghc_hs_iface, IFACE_RUN_SPARKS);
        let tso = createIOThread(cap, stack_words, action);
        setThreadLabel(cap, tso, c"spark evaluator".as_ptr());
        appendToRunQueue(cap, tso);
    }
}

/// Try to enqueue a spark and update its capability counters.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newSpark(reg: *mut c_void, spark: *mut c_void) -> isize {
    #[cfg(ghc_rts_threaded)]
    unsafe {
        let cap = reg.cast::<u8>().sub(CAP_REG_OFFSET);
        let counter = if spark.addr() & CLOSURE_TAG_MASK != 0 {
            CAP_SPARK_DUD
        } else {
            let info: *const u8 = read(spark.cast(), 0);
            let kind = info.sub(INFO_TYPE_BACK).cast::<u16>().read() as usize;
            if kind >= 66 || closure_flags[kind] & 4 != 0 {
                CAP_SPARK_DUD
            } else if pushWSDeque(read(cap, CAP_SPARKS), spark) {
                CAP_SPARK_CREATED
            } else {
                CAP_SPARK_OVERFLOWED
            }
        };
        let count = cap.add(counter).cast::<usize>();
        count.write(count.read().wrapping_add(1));
    }
    #[cfg(not(ghc_rts_threaded))]
    {
        let _ = (reg, spark);
    }
    1
}

type RootVisitor = unsafe extern "C" fn(*mut c_void, *mut *mut u8);

/// Visit each spark as a strong root before a sequential collection.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn traverseSparkQueue(visitor: RootVisitor, user: *mut c_void, cap: *mut u8) {
    unsafe {
        let pool: *mut u8 = read(cap, CAP_SPARKS);
        let top = AtomicIsize::from_ptr(pool.add(SPARK_TOP).cast()).load(Ordering::Acquire);
        let bottom = AtomicIsize::from_ptr(pool.add(SPARK_BOTTOM).cast()).load(Ordering::Acquire);
        let mask: usize = read(pool, SPARK_MODULO);
        let elements: *mut *mut u8 = read(pool, SPARK_ELEMENTS);
        for index in top..bottom {
            visitor(user, elements.add(index as usize & mask));
        }
    }
}

// Note [Conservative spark retention]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// This first collector treats queued sparks as roots. GC updates their slots.
// Keep every queued spark and normalize deque indices after collection.
// The fixed deque capacity bounds this extra retention.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pruneSparkQueue(_nonmoving_finished: bool, cap: *mut u8) {
    unsafe {
        let pool: *mut u8 = read(cap, CAP_SPARKS);
        let top_ptr = AtomicIsize::from_ptr(pool.add(SPARK_TOP).cast());
        let bottom_ptr = AtomicIsize::from_ptr(pool.add(SPARK_BOTTOM).cast());
        let bottom = bottom_ptr.load(Ordering::Relaxed);
        let top = top_ptr.load(Ordering::Relaxed).min(bottom);
        let mask: usize = read(pool, SPARK_MODULO);
        let shift = top & !(mask as isize);
        top_ptr.store(top - shift, Ordering::Relaxed);
        bottom_ptr.store(bottom - shift, Ordering::Relaxed);
    }
}

/// Mark a capability's scheduler roots and prepare its STM free lists.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCapability(
    visitor: RootVisitor,
    user: *mut c_void,
    cap: *mut u8,
    no_mark_sparks: bool,
) {
    unsafe {
        visitor(user, cap.add(CAP_RUN_QUEUE_HD).cast());
        visitor(user, cap.add(CAP_RUN_QUEUE_TL).cast());
        visitor(user, cap.add(CAP_INBOX).cast());
        let mut incall: *mut u8 = read(cap, CAP_SUSPENDED_CCALLS);
        while !incall.is_null() {
            visitor(user, incall.add(INCALL_SUSPENDED_TSO).cast());
            incall = read(incall, INCALL_NEXT);
        }
        if !no_mark_sparks {
            traverseSparkQueue(visitor, user, cap);
        }
        // The selected threaded MIO manager keeps no GC roots in CapIOManager.
        stmPreGCHook(cap.cast());
    }
}

/// Mark the roots of every active capability.
#[cfg(ghc_rts_threaded)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn markCapabilities(visitor: RootVisitor, user: *mut c_void) {
    unsafe {
        let count =
            AtomicU32::from_ptr((&raw const n_capabilities).cast_mut()).load(Ordering::Relaxed);
        for index in 0..count {
            markCapability(
                visitor,
                user,
                capabilities.add(index as usize).read(),
                false,
            );
        }
    }
}
