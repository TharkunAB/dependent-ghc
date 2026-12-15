#![no_std]
#![cfg(all(not(ghc_rts_threaded), not(ghc_rts_profiling)))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, AtomicUsize, Ordering};

include!(env!("VANILLA_RUNTIME_LAYOUT_RS"));

unsafe extern "C" {
    static stg_NO_TREC_closure: u8;
    static RtsFlags: u8;
    static mut ghc_hs_iface: *mut u8;
    static mut allocLimitKill: bool;
    static mut allocLimitRunHook: bool;
    static mut g0: *mut u8;
    static large_alloc_lim: usize;
    fn stmValidateNestOfTransactions(
        cap: *mut c_void,
        trec: *mut c_void,
        optimistic: c_int,
    ) -> c_int;
    fn throwToSingleThreaded_(
        cap: *mut c_void,
        tso: *mut c_void,
        exception: *mut c_void,
        stop_at_atomically: bool,
    );
    fn throwToSelf(cap: *mut c_void, tso: *mut c_void, exception: *mut c_void);
    fn rts_apply(cap: *mut c_void, function: *mut c_void, argument: *mut c_void) -> *mut c_void;
    fn createIOThread(cap: *mut c_void, stack_words: usize, action: *mut c_void) -> *mut u8;
    fn setThreadLabel(cap: *mut c_void, tso: *mut c_void, label: *mut c_char);
    fn pushOnRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn appendToRunQueue(cap: *mut c_void, tso: *mut c_void);
    fn getNewNursery(cap: *mut u8) -> bool;
    fn allocGroupOnNode_lock(node: u32, blocks: usize) -> *mut u8;
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

#[inline]
unsafe fn iface_closure(offset: usize) -> *mut u8 {
    unsafe { read(ghc_hs_iface, offset) }
}

/// Validate a returning TSO and apply its allocation-limit policy.
///
/// # Safety
///
/// `cap` must own `tso` after it returned from STG code.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_post_run_thread(cap: *mut u8, tso: *mut u8) {
    unsafe {
        let trec = read::<*mut u8>(tso, TSO_TREC);
        if trec != (&raw const stg_NO_TREC_closure).cast_mut()
            && AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed)
                == NOT_BLOCKED_VALUE as u32
            && stmValidateNestOfTransactions(cap.cast(), trec.cast(), 1) == 0
        {
            throwToSingleThreaded_(cap.cast(), tso.cast(), ptr::null_mut(), true);
        }
        let limit = read::<i64>(tso, TSO_ALLOC_LIMIT);
        let tso_flags = read::<u32>(tso, TSO_FLAGS);
        if limit < 0 && tso_flags & TSO_ALLOC_LIMIT_BIT as u32 != 0 {
            if allocLimitKill {
                throwToSelf(
                    cap.cast(),
                    tso.cast(),
                    iface_closure(IFACE_ALLOC_EXCEPTION).cast(),
                );
                let grace =
                    read::<usize>(&raw const RtsFlags, FLAGS_ALLOC_GRACE).wrapping_mul(BLOCK_BYTES);
                write(tso, TSO_ALLOC_LIMIT, grace as i64);
            } else {
                write(tso, TSO_FLAGS, tso_flags & !(TSO_ALLOC_LIMIT_BIT as u32));
            }
            if allocLimitRunHook {
                let action = rts_apply(
                    cap.cast(),
                    iface_closure(IFACE_ALLOC_HOOK).cast(),
                    tso.cast(),
                );
                let hook = createIOThread(
                    cap.cast(),
                    read::<u32>(&raw const RtsFlags, FLAGS_INITIAL_STACK) as usize,
                    action,
                );
                setThreadLabel(
                    cap.cast(),
                    hook.cast(),
                    c"allocation limit handler thread".as_ptr().cast_mut(),
                );
                pushOnRunQueue(cap.cast(), hook.cast());
            }
        }
    }
}

#[inline]
unsafe fn want_gc(cap: *mut u8) -> bool {
    unsafe {
        let current = read::<*mut u8>(cap, CAP_CURRENT_NURSERY);
        (read::<*mut u8>(current, BDESC_LINK).is_null() && !getNewNursery(cap))
            || AtomicUsize::from_ptr(g0.add(GEN_NEW_LARGE_WORDS).cast()).load(Ordering::Relaxed)
                >= large_alloc_lim
    }
}

/// Queue a TSO after a heap overflow and extend its nursery if possible.
///
/// # Safety
///
/// The current Task must own `cap` and `tso`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_schedule_handle_heap_overflow(
    cap: *mut u8,
    tso: *mut u8,
) -> bool {
    unsafe {
        let context = AtomicI32::from_ptr(cap.add(CAP_CONTEXT_SWITCH).cast());
        if read::<*mut u8>(cap, CAP_HPLIM).is_null() || context.load(Ordering::Relaxed) != 0 {
            context.store(0, Ordering::Relaxed);
            appendToRunQueue(cap.cast(), tso.cast());
        } else {
            pushOnRunQueue(cap.cast(), tso.cast());
        }

        let allocated = read::<usize>(cap, CAP_HPALLOC);
        if allocated > BLOCK_BYTES {
            let blocks = allocated.div_ceil(BLOCK_BYTES);
            if blocks > BLOCKS_PER_MBLOCK_VALUE {
                barf(c"native vanilla scheduler: allocation exceeds one megablock".as_ptr());
            }
            let current = read::<*mut u8>(cap, CAP_CURRENT_NURSERY);
            let nursery = read::<*mut u8>(cap, CAP_NURSERY);
            if !read::<*mut u8>(current, BDESC_LINK).is_null()
                || read::<usize>(nursery, NURSERY_N_BLOCKS) == 1
            {
                let new_block = allocGroupOnNode_lock(read(cap, CAP_NODE), blocks);
                let old_count = read::<usize>(nursery, NURSERY_N_BLOCKS);
                write(nursery, NURSERY_N_BLOCKS, old_count.wrapping_add(blocks));
                let next = read::<*mut u8>(current, BDESC_LINK);
                write(new_block, BDESC_LINK, next);
                write(new_block, BDESC_BACK, current);
                if !next.is_null() {
                    write(next, BDESC_BACK, new_block);
                }
                write(current, BDESC_LINK, new_block);
                let generation = g0;
                let gen_no = read::<u32>(generation, GEN_NO) as u16;
                for index in 0..blocks {
                    let descriptor = new_block.add(index * BDESC_SIZE);
                    AtomicPtr::from_ptr(descriptor.add(BDESC_GEN).cast())
                        .store(generation, Ordering::Relaxed);
                    write(descriptor, BDESC_GEN_NO, gen_no);
                    write(descriptor, BDESC_DEST_NO, gen_no);
                    let start = read::<*mut usize>(descriptor, BDESC_START);
                    write(descriptor, BDESC_FREE, start);
                    write(descriptor, BDESC_FLAGS, 0u16);
                }
                let start = read::<*mut usize>(current, BDESC_START);
                let free = read::<*mut usize>(current, BDESC_FREE);
                let used = free.offset_from(start) as u64;
                let total = read::<u64>(cap, CAP_TOTAL_ALLOCATED);
                write(cap, CAP_TOTAL_ALLOCATED, total.wrapping_add(used));
                write(cap, CAP_CURRENT_NURSERY, new_block);
                return false;
            }
        }
        want_gc(cap)
    }
}
