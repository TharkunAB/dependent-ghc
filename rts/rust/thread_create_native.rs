#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::{c_char, c_int, c_void};
use core::ptr::{null_mut, write_bytes};
use core::sync::atomic::{AtomicU64, Ordering};

include!(env!("THREAD_CREATE_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const _: () = assert!(WORD_BYTES == 8 && TSO_WORDS * WORD_BYTES == TSO_BYTES);

static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(1);

unsafe extern "C" {
    static mut g0: *mut u8;
    static stg_STACK_info: u8;
    static stg_TSO_info: u8;
    static stg_stop_thread_info: u8;
    static stg_enter_info: u8;
    static stg_ap_v_info: u8;
    static stg_forceIO_info: u8;
    static stg_END_TSO_QUEUE_closure: u8;
    static stg_NO_TREC_closure: u8;
    static RtsFlags: u8;
    static enabled_capabilities: u32;
    #[cfg(ghc_rts_threaded)]
    static mut sched_mutex: u8;
    fn allocate(cap: *mut u8, words: usize) -> *mut u8;
    fn scheduleWaitThread(tso: *mut u8, result: *mut *mut u8, cap: *mut *mut u8);
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_lock(mutex: *mut c_void) -> c_int;
    #[cfg(ghc_rts_threaded)]
    fn pthread_mutex_unlock(mutex: *mut c_void) -> c_int;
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
unsafe fn lock_scheduler() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_lock((&raw mut sched_mutex).cast()) } != 0 {
        unsafe { barf(c"thread scheduler lock failed".as_ptr()) };
    }
}

#[inline]
unsafe fn unlock_scheduler() {
    #[cfg(ghc_rts_threaded)]
    if unsafe { pthread_mutex_unlock((&raw mut sched_mutex).cast()) } != 0 {
        unsafe { barf(c"thread scheduler unlock failed".as_ptr()) };
    }
}

#[inline]
fn round_to_mblocks(words: usize) -> usize {
    if words <= BLOCKS_PER_MBLOCK_VALUE * BLOCK_WORDS {
        return words;
    }
    let adjusted = words
        .checked_add(FIRST_BLOCK_WORDS)
        .unwrap_or_else(|| unsafe { barf(c"thread stack size overflow".as_ptr()) });
    let blocks = adjusted / MBLOCK_WORDS;
    let rounded = if adjusted % MBLOCK_WORDS < MBLOCK_WORDS / 2 {
        blocks
    } else {
        blocks + 1
    };
    rounded * MBLOCK_WORDS - FIRST_BLOCK_WORDS
}

// Note [Thread creation publication]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The new TSO is private until it enters the generation thread list.
// Assign its ID and publish it while holding the scheduler mutex.
// The mutex release makes the initialized TSO visible to other tasks.

/// Allocate a TSO and its initial stack.
///
/// # Safety
///
/// `cap` must be an initialized capability. Storage and the scheduler must
/// be initialized before this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn createThread(cap: *mut u8, size: usize) -> *mut u8 {
    unsafe {
        let total_words = size.max(MIN_THREAD_WORDS);
        let stack_words = round_to_mblocks(total_words - TSO_WORDS);
        let stack_size = u32::try_from(stack_words - STACK_WORDS)
            .unwrap_or_else(|_| barf(c"thread stack size exceeds native limit".as_ptr()));
        let stack = allocate(cap, stack_words);
        write(stack, STACK_INFO, (&raw const stg_STACK_info).cast::<u8>());
        write(stack, STACK_SIZE, stack_size);
        write(stack, STACK_DIRTY, STACK_DIRTY_VALUE as u8);
        write(stack, STACK_MARKING, 0u8);
        let stop =
            stack.add(STACK_DATA + stack_size as usize * WORD_BYTES - STOP_WORDS * WORD_BYTES);
        write(stack, STACK_SP, stop);
        stop.cast::<*const u8>()
            .write((&raw const stg_stop_thread_info).cast());

        let tso = allocate(cap, TSO_WORDS);
        write_bytes(tso, 0, TSO_BYTES);
        write(tso, TSO_INFO, (&raw const stg_TSO_info).cast::<u8>());
        write(tso, TSO_STACK, stack);
        write(tso, TSO_WHAT_NEXT, THREAD_RUN_GHC_VALUE as u16);
        let queue_end = (&raw const stg_END_TSO_QUEUE_closure).cast_mut();
        write(tso, TSO_LINK, queue_end);
        write(tso, TSO_BLOCK_PREV, queue_end);
        write(tso, TSO_WHY_BLOCKED, NOT_BLOCKED_VALUE as u32);
        write(tso, TSO_BLOCKED_EXCEPTIONS, queue_end);
        write(tso, TSO_BQ, queue_end);
        write(tso, TSO_FLAGS, 0u32);
        write(tso, TSO_DIRTY, 1u32);
        write(tso, TSO_SAVED_ERRNO, 0u32);
        write(tso, TSO_BOUND, null_mut::<u8>());
        write(tso, TSO_CAP, cap);
        write(tso, TSO_TOTAL_STACK, stack_size);
        write(tso, TSO_ALLOC_LIMIT, 0i64);
        write(tso, TSO_TUPLE_SPILL, 0usize);
        write(tso, TSO_TREC, (&raw const stg_NO_TREC_closure).cast_mut());
        write(tso, TSO_LABEL, null_mut::<u8>());

        lock_scheduler();
        write(tso, TSO_ID, NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed));
        let generation = g0;
        let head = read::<*mut u8>(generation, GEN_THREADS);
        write(tso, TSO_GLOBAL_LINK, head);
        write(generation, GEN_THREADS, tso);
        unlock_scheduler();
        tso
    }
}

#[inline]
unsafe fn push(tso: *mut u8, value: *const u8) {
    unsafe {
        let stack = read::<*mut u8>(tso, TSO_STACK);
        let next = read::<*mut u8>(stack, STACK_SP).sub(WORD_BYTES);
        write(stack, STACK_SP, next);
        next.cast::<*const u8>().write(value);
    }
}

/// Create a thread that enters a closure.
///
/// # Safety
///
/// `cap` and `closure` must be valid RTS pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn createGenThread(cap: *mut u8, size: usize, closure: *mut u8) -> *mut u8 {
    unsafe {
        let tso = createThread(cap, size);
        push(tso, closure);
        push(tso, &raw const stg_enter_info);
        tso
    }
}

/// Create a thread that runs an IO action.
///
/// # Safety
///
/// `cap` and `closure` must be valid RTS pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn createIOThread(cap: *mut u8, size: usize, closure: *mut u8) -> *mut u8 {
    unsafe {
        let tso = createThread(cap, size);
        push(tso, &raw const stg_ap_v_info);
        push(tso, closure);
        push(tso, &raw const stg_enter_info);
        tso
    }
}

/// Create a thread that forces the result of an IO action.
///
/// # Safety
///
/// `cap` and `closure` must be valid RTS pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn createStrictIOThread(
    cap: *mut u8,
    size: usize,
    closure: *mut u8,
) -> *mut u8 {
    unsafe {
        let tso = createThread(cap, size);
        push(tso, &raw const stg_forceIO_info);
        push(tso, &raw const stg_ap_v_info);
        push(tso, closure);
        push(tso, &raw const stg_enter_info);
        tso
    }
}

/// Evaluate an IO action and force its result.
///
/// # Safety
///
/// `cap` is a live capability slot. `closure` is an IO action.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_evalIO(cap: *mut *mut u8, closure: *mut u8, result: *mut *mut u8) {
    unsafe {
        let stack_words = read::<u32>((&raw const RtsFlags).cast(), FLAGS_INITIAL_STACK);
        let tso = createStrictIOThread(cap.read(), stack_words as usize, closure);
        scheduleWaitThread(tso, result, cap);
    }
}

/// Evaluate an IO action from a bound incall.
///
/// # Safety
///
/// `cap` is a live capability slot owned by the current Task.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rts_inCall(cap: *mut *mut u8, closure: *mut u8, result: *mut *mut u8) {
    unsafe {
        let current_cap = cap.read();
        let stack_words = read::<u32>((&raw const RtsFlags).cast(), FLAGS_INITIAL_STACK);
        let tso = createStrictIOThread(current_cap, stack_words as usize, closure);
        let task = read::<*mut u8>(current_cap, CAP_RUNNING_TASK);
        let preferred = read::<c_int>(task, TASK_PREFERRED);
        if preferred != -1 {
            if enabled_capabilities == 0
                || read::<u32>(current_cap, CAP_NO) != preferred as u32 % enabled_capabilities
            {
                barf(c"incall capability affinity mismatch".as_ptr());
            }
            let flags = read::<u32>(tso, TSO_FLAGS);
            write(tso, TSO_FLAGS, flags | TSO_LOCKED_VALUE as u32);
        }
        scheduleWaitThread(tso, result, cap);
    }
}
