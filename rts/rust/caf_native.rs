#![no_std]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

include!(env!("CAF_NATIVE_LAYOUT_RS"));

const _: () = {
    assert!(STATIC_LIST_TAG == 3);
    assert!(CAF_INFO == BH_INFO);
    assert!(CAF_INFO == 0);
    assert!(BH_WORDS > 0);
};

unsafe extern "C" {
    static RtsFlags: u8;
    static mut oldest_gen: *mut u8;
    static mut sm_mutex: u8;
    static mut dyn_caf_list: *mut u8;
    static mut debug_caf_list: *mut u8;
    static mut revertible_caf_list: *mut u8;
    static keepCAFs: bool;
    static highMemDynamic: bool;
    static stg_WHITEHOLE_info: u8;
    static stg_CAF_BLACKHOLE_info: u8;
    static stg_IND_STATIC_info: u8;
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    static mut nonmoving_write_barrier_enabled: usize;
    #[cfg(ghc_rts_profiling)]
    static era: u32;
    #[cfg(ghc_rts_profiling)]
    static user_era: usize;
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    fn nonmovingAllocate(cap: *mut u8, words: usize) -> *mut u8;
    #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
    fn updateRemembSetPushClosure(cap: *mut u8, closure: *mut u8);
    fn recordMutableCap(closure: *const u8, cap: *mut u8, generation: u32);
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_profiling)]
    fn doingLDVProfiling() -> bool;
    #[cfg(ghc_rts_profiling)]
    fn doingRetainerProfiling() -> bool;
    #[cfg(ghc_rts_profiling)]
    fn doingErasProfiling() -> bool;
    fn barf(format: *const c_char, ...) -> !;
}

unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read_unaligned() }
}

unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write_unaligned(value) }
}

unsafe fn cap_from_reg(reg: *mut u8) -> *mut u8 {
    reg.wrapping_sub(CAP_REG_OFFSET)
}

unsafe fn sm_lock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_lock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"CAF storage mutex lock failed".as_ptr()) };
    }
}

unsafe fn sm_unlock() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut sm_mutex).cast()) } != 0 {
        unsafe { barf(c"CAF storage mutex unlock failed".as_ptr()) };
    }
}

unsafe fn nonmoving_enabled() -> bool {
    unsafe { read::<u8>(&raw const RtsFlags, FLAGS_USE_NONMOVING) != 0 }
}

unsafe fn make_blackhole(reg: *mut u8, caf: *mut u8) -> *mut u8 {
    unsafe {
        let info = AtomicPtr::<u8>::from_ptr(caf.add(CAF_INFO).cast::<*mut u8>());
        let original = info.load(Ordering::Relaxed);
        #[cfg(ghc_rts_threaded)]
        {
            let whitehole = (&raw const stg_WHITEHOLE_info).cast_mut();
            if original == (&raw const stg_IND_STATIC_info).cast_mut() || original == whitehole {
                return ptr::null_mut();
            }
            if info
                .compare_exchange(original, whitehole, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return ptr::null_mut();
            }
        }
        let cap = cap_from_reg(reg);
        #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
        if nonmoving_enabled()
            && AtomicUsize::from_ptr(&raw mut nonmoving_write_barrier_enabled)
                .load(Ordering::Relaxed)
                != 0
        {
            let table = original.sub(THUNK_INFO_BYTES);
            let displacement = read::<i32>(table, THUNK_INFO_SRT) as isize;
            if displacement != 0 {
                updateRemembSetPushClosure(cap, original.wrapping_offset(displacement));
            }
        }
        write(caf, CAF_SAVED_INFO, original);
        let blackhole = if nonmoving_enabled() {
            #[cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]
            {
                let blackhole = nonmovingAllocate(cap, BH_WORDS);
                let generation = oldest_gen;
                if generation.is_null() {
                    barf(c"CAF storage is not initialized".as_ptr());
                }
                recordMutableCap(blackhole, cap, read::<u32>(generation, GEN_NO));
                blackhole
            }
            #[cfg(not(all(ghc_rts_threaded, not(ghc_rts_profiling))))]
            barf(c"This RTS way does not support nonmoving CAF allocation".as_ptr())
        } else {
            allocate(cap, BH_WORDS)
        };
        let tso = read::<*mut u8>(cap, CAP_CURRENT_TSO);
        write(blackhole, BH_INDIRECTEE, tso);
        #[cfg(ghc_rts_profiling)]
        {
            let ccs = read::<*mut u8>(caf, CAF_PROF_CCS);
            write(blackhole, BH_PROF_CCS, ccs);
            if doingLDVProfiling() {
                write(
                    blackhole,
                    BH_PROF_HP,
                    ((era as usize) << LDV_SHIFT_VALUE) | LDV_STATE_CREATE_VALUE,
                );
            } else if doingRetainerProfiling() {
                write(blackhole, BH_PROF_HP, 0usize);
            } else if doingErasProfiling() {
                write(blackhole, BH_PROF_HP, user_era);
            }
        }
        AtomicPtr::<u8>::from_ptr(blackhole.add(BH_INFO).cast::<*mut u8>()).store(
            (&raw const stg_CAF_BLACKHOLE_info).cast_mut(),
            Ordering::Relaxed,
        );
        AtomicPtr::<u8>::from_ptr(caf.add(CAF_INDIRECTEE).cast::<*mut u8>())
            .store(blackhole, Ordering::Release);
        info.store(
            (&raw const stg_IND_STATIC_info).cast_mut(),
            Ordering::Release,
        );
        blackhole
    }
}

unsafe fn push_caf(head: *mut *mut u8, caf: *mut u8) {
    unsafe {
        sm_lock();
        write(caf, CAF_STATIC_LINK, head.read());
        head.write(caf.map_addr(|address| address | STATIC_LIST_TAG));
        sm_unlock();
    }
}

unsafe fn record_old_generation(reg: *mut u8, caf: *mut u8) {
    unsafe {
        let generation = oldest_gen;
        if generation.is_null() {
            barf(c"CAF storage is not initialized".as_ptr());
        }
        let number = read::<u32>(generation, GEN_NO);
        if number != 0 && !nonmoving_enabled() {
            recordMutableCap(caf, cap_from_reg(reg), number);
        }
    }
}

/// Claim a static CAF and place it on the appropriate GC list.
///
/// # Safety
///
/// `reg` must identify a live capability register table. `caf` must be a
/// writable static thunk with a valid info pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newCAF(reg: *mut u8, caf: *mut u8) -> *mut u8 {
    unsafe {
        let blackhole = make_blackhole(reg, caf);
        if blackhole.is_null() {
            return blackhole;
        }
        if keepCAFs && !(highMemDynamic && caf.addr() > HIGH_MEM_CAF_CUTOFF) {
            push_caf(&raw mut dyn_caf_list, caf);
        } else {
            record_old_generation(reg, caf);
            if DEBUG_ENABLED != 0 {
                sm_lock();
                write(caf, CAF_SAVED_INFO, debug_caf_list);
                debug_caf_list = caf;
                sm_unlock();
            }
        }
        blackhole
    }
}

/// Claim a CAF whose object code can be reverted by GHCi.
///
/// # Safety
///
/// `reg` and `caf` must satisfy the `newCAF` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newRetainedCAF(reg: *mut u8, caf: *mut u8) -> *mut u8 {
    unsafe {
        let blackhole = make_blackhole(reg, caf);
        if !blackhole.is_null() {
            push_caf(&raw mut revertible_caf_list, caf);
        }
        blackhole
    }
}

/// Claim a CAF that can be collected with the oldest generation.
///
/// # Safety
///
/// `reg` and `caf` must satisfy the `newCAF` contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn newGCdCAF(reg: *mut u8, caf: *mut u8) -> *mut u8 {
    unsafe {
        let blackhole = make_blackhole(reg, caf);
        if !blackhole.is_null() {
            record_old_generation(reg, caf);
        }
        blackhole
    }
}
