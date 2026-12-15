#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU16, AtomicU32, Ordering};

include!(env!("RAISE_ASYNC_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = size_of::<usize>();
const BLOCKEX: u32 = TSO_BLOCKEX_VALUE as u32;
const INTERRUPTIBLE: u32 = TSO_INTERRUPTIBLE_VALUE as u32;

unsafe extern "C" {
    static stg_enter_info: u8;
    static stg_dummy_ret_closure: u8;
    static stg_AP_STACK_info: u8;
    static stg_AP_STACK_NOUPD_info: u8;
    static stg_unmaskAsyncExceptionszh_ret_info: u8;
    static stg_maskAsyncExceptionszh_ret_info: u8;
    static stg_maskUninterruptiblezh_ret_info: u8;
    static stg_ctoi_t_info: u8;
    static stg_ap_pv_info: u8;
    static stg_ret_p_info: u8;
    static stg_NO_TREC_closure: u8;
    static stg_atomically_info: u8;
    #[cfg(ghc_rts_debug)]
    static RtsFlags: u8;
    static mut ALLOC_UP_THK_ctr: isize;
    static mut ALLOC_SE_THK_ctr: isize;
    static mut ALLOC_THK_gds: isize;

    fn allocate(cap: *mut c_void, words: usize) -> Ptr;
    fn dirty_TSO(cap: *mut c_void, tso: Ptr);
    fn dirty_STACK(cap: *mut c_void, stack: Ptr);
    fn updateThunk(cap: *mut c_void, tso: Ptr, updatee: Ptr, value: Ptr);
    fn threadStackUnderflow(cap: *mut c_void, tso: Ptr) -> usize;
    fn stmCondemnTransaction(cap: *mut c_void, trec: Ptr);
    fn stmAbortTransaction(cap: *mut c_void, trec: Ptr);
    fn stmFreeAbortedTRec(cap: *mut c_void, trec: Ptr);
    fn stmAbortNestedCatchRetryTransaction(cap: Ptr, tso: Ptr, frame: Ptr);
    fn appendToRunQueue(cap: *mut c_void, tso: Ptr);
    #[cfg(ghc_rts_debug)]
    fn checkTSO(tso: Ptr);
}

#[inline]
unsafe fn word(base: *const u8, offset: usize) -> usize {
    unsafe { base.add(offset).cast::<usize>().read() }
}

#[inline]
unsafe fn write_word(base: Ptr, offset: usize, value: usize) {
    unsafe { base.add(offset).cast::<usize>().write(value) }
}

#[inline]
unsafe fn read_ptr(base: *const u8, offset: usize) -> Ptr {
    unsafe { base.add(offset).cast::<Ptr>().read() }
}

#[inline]
unsafe fn write_ptr(base: Ptr, offset: usize, value: Ptr) {
    unsafe { base.add(offset).cast::<Ptr>().write(value) }
}

#[inline]
unsafe fn frame_info(frame: Ptr) -> Ptr {
    unsafe { AtomicPtr::from_ptr(frame.cast()).load(Ordering::Relaxed) }
}

#[inline]
unsafe fn frame_type(info: Ptr) -> usize {
    unsafe { info.sub(RET_TYPE_BACK).cast::<u32>().read() as usize }
}

#[inline]
unsafe fn frame_words(frame: Ptr, info: Ptr, kind: usize) -> usize {
    unsafe {
        if kind == RET_FUN_FRAME_TYPE {
            RET_FUN_HEADER_WORDS + word(frame, RET_FUN_SIZE)
        } else if kind == RET_BIG_FRAME_TYPE {
            let offset = info.sub(RET_LAYOUT_BACK).cast::<i32>().read() as isize;
            1 + info.wrapping_offset(offset).cast::<usize>().read()
        } else if kind == RET_BCO_FRAME_TYPE {
            let bco = read_ptr(frame, WORD_BYTES);
            2 + word(bco, BCO_BITMAP)
        } else {
            1 + (word(info.sub(RET_LAYOUT_BACK), 0) & BITMAP_SIZE_MASK_VALUE)
        }
    }
}

#[inline]
unsafe fn set_info(closure: Ptr, offset: usize, info: *const u8) {
    unsafe {
        AtomicPtr::from_ptr(closure.add(offset).cast()).store(info.cast_mut(), Ordering::Relaxed);
    }
}

#[inline]
unsafe fn tick_allocation(update: bool, words: usize) {
    if TICKY_ENABLED != 0 {
        unsafe {
            let counter = if update {
                &raw mut ALLOC_UP_THK_ctr
            } else {
                &raw mut ALLOC_SE_THK_ctr
            };
            counter.write(counter.read().wrapping_add(1));
            let goods = &raw mut ALLOC_THK_gds;
            goods.write(goods.read().wrapping_add(words as isize));
        }
    }
}

#[inline]
unsafe fn save_stack(cap: *mut c_void, sp: Ptr, frame: Ptr, update: bool) -> (Ptr, usize) {
    let words = (frame as usize - sp as usize) / WORD_BYTES - 1;
    let ap_words = AP_STACK_HEADER_WORDS + words;
    let ap = unsafe { allocate(cap, ap_words) };
    unsafe {
        write_word(ap, AP_STACK_SIZE, words);
        write_ptr(ap, AP_STACK_FUN, read_ptr(sp, 0));
        ptr::copy_nonoverlapping(
            sp.add(WORD_BYTES),
            ap.add(AP_STACK_PAYLOAD),
            words * WORD_BYTES,
        );
        set_info(
            ap,
            AP_STACK_INFO,
            if update {
                &raw const stg_AP_STACK_info
            } else {
                &raw const stg_AP_STACK_NOUPD_info
            },
        );
        tick_allocation(update, ap_words);
    }
    (ap, words)
}

#[inline]
unsafe fn flags_slot(tso: Ptr) -> &'static AtomicU32 {
    unsafe { AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()) }
}

// Note [Native asynchronous stack unwind]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The top stack word is the closure that resumes the current computation.
// Each update or underflow frame saves that closure and the preceding stack
// words in an AP_STACK. An update frame publishes its AP_STACK through
// updateThunk. An underflow frame transfers the saved closure to the next
// stack chunk. A catch frame applies its handler before another asynchronous
// exception can replace the pending exception.

/// Raise an asynchronous exception in a thread owned by this capability.
///
/// # Safety
///
/// The caller must own the TSO and pass a valid stack and stop frame.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn raiseAsync(
    cap: *mut c_void,
    tso: Ptr,
    exception: Ptr,
    stop_at_atomically: bool,
    stop_here: Ptr,
) -> Ptr {
    let mut stack = unsafe { read_ptr(tso, TSO_STACKOBJ) };
    unsafe {
        dirty_TSO(cap, tso);
        dirty_STACK(cap, stack);
    }
    let mut sp = unsafe { read_ptr(stack, STACK_SP) };
    let updatee = if stop_here.is_null() {
        ptr::null_mut()
    } else {
        unsafe { read_ptr(stop_here, UPDATEE) }
    };

    if unsafe { read_ptr(sp, 0) } == (&raw const stg_enter_info).cast_mut() {
        sp = sp.wrapping_add(WORD_BYTES);
    } else {
        sp = sp.wrapping_sub(WORD_BYTES);
        unsafe { write_ptr(sp, 0, (&raw const stg_dummy_ret_closure).cast_mut()) };
    }

    let mut frame = sp.wrapping_add(WORD_BYTES);
    while stop_here.is_null() || (frame as usize) < (stop_here as usize) {
        let info = unsafe { frame_info(frame) };
        let kind = unsafe { frame_type(info) };
        if kind == UPDATE_FRAME_TYPE {
            let (mut ap, _) = unsafe { save_stack(cap, sp, frame, true) };
            let frame_updatee = unsafe { read_ptr(frame, UPDATEE) };
            if frame_updatee == updatee {
                ap = updatee;
            } else {
                unsafe { updateThunk(cap, tso, frame_updatee, ap) };
            }
            sp = frame.wrapping_add((UPDATE_FRAME_WORDS - 1) * WORD_BYTES);
            unsafe { write_ptr(sp, 0, ap) };
            frame = sp.wrapping_add(WORD_BYTES);
            continue;
        }
        if kind == UNDERFLOW_FRAME_TYPE {
            let (ap, _) = unsafe { save_stack(cap, sp, frame, false) };
            unsafe {
                write_ptr(stack, STACK_SP, frame);
                threadStackUnderflow(cap, tso);
                stack = read_ptr(tso, TSO_STACKOBJ);
                sp = read_ptr(stack, STACK_SP).wrapping_sub(WORD_BYTES);
                write_ptr(sp, 0, ap);
            }
            frame = sp.wrapping_add(WORD_BYTES);
            continue;
        }
        if kind == STOP_FRAME_TYPE {
            unsafe {
                AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
                    .store(THREAD_KILLED_VALUE as u16, Ordering::Relaxed);
                write_ptr(
                    stack,
                    STACK_SP,
                    frame.wrapping_add(STOP_FRAME_WORDS * WORD_BYTES),
                );
            }
            break;
        }
        if kind == CATCH_FRAME_TYPE && !exception.is_null() {
            let handler = unsafe { read_ptr(frame, CATCH_HANDLER) };
            sp = frame.wrapping_add(unsafe { frame_words(frame, info, kind) } * WORD_BYTES);
            let flags = unsafe { flags_slot(tso) };
            let old = flags.load(Ordering::Relaxed);
            if old & BLOCKEX == 0 {
                sp = sp.wrapping_sub(WORD_BYTES);
                unsafe {
                    write_ptr(
                        sp,
                        0,
                        (&raw const stg_unmaskAsyncExceptionszh_ret_info).cast_mut(),
                    )
                };
            }
            if old & (BLOCKEX | INTERRUPTIBLE) != BLOCKEX {
                flags.store(old | BLOCKEX | INTERRUPTIBLE, Ordering::Relaxed);
            }
            sp = sp.wrapping_sub(4 * WORD_BYTES);
            unsafe {
                write_ptr(sp, 0, (&raw const stg_enter_info).cast_mut());
                write_ptr(sp, WORD_BYTES, handler);
                write_ptr(sp, 2 * WORD_BYTES, (&raw const stg_ap_pv_info).cast_mut());
                write_ptr(sp, 3 * WORD_BYTES, exception);
                write_ptr(stack, STACK_SP, sp);
                AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
                    .store(THREAD_RUN_GHC_VALUE as u16, Ordering::Relaxed);
            }
            break;
        }
        if kind == ATOM_FRAME_TYPE {
            let trec = unsafe { read_ptr(tso, TSO_TREC) };
            if stop_at_atomically {
                unsafe {
                    stmCondemnTransaction(cap, trec);
                    sp = frame.wrapping_sub(2 * WORD_BYTES);
                    write_ptr(stack, STACK_SP, sp);
                    write_ptr(sp, WORD_BYTES, (&raw const stg_NO_TREC_closure).cast_mut());
                    write_ptr(sp, 0, (&raw const stg_ret_p_info).cast_mut());
                    AtomicU16::from_ptr(tso.add(TSO_WHAT_NEXT).cast())
                        .store(THREAD_RUN_GHC_VALUE as u16, Ordering::Relaxed);
                }
                break;
            }
            let outer = unsafe { read_ptr(trec, TREC_OUTER) };
            unsafe {
                stmAbortTransaction(cap, trec);
                stmFreeAbortedTRec(cap, trec);
                write_ptr(tso, TSO_TREC, outer);
            }
            let atomically = unsafe { allocate(cap, THUNK_HEADER_WORDS + 1) };
            unsafe {
                write_ptr(atomically, THUNK_PAYLOAD, read_ptr(frame, ATOM_CODE));
                set_info(atomically, THUNK_INFO, &raw const stg_atomically_info);
                tick_allocation(false, 1);
            }
            frame = frame.wrapping_add(ATOM_FRAME_WORDS * WORD_BYTES);
            sp = frame.wrapping_sub(WORD_BYTES);
            unsafe { write_ptr(sp, 0, atomically) };
            continue;
        }
        if kind == CATCH_STM_FRAME_TYPE {
            let trec = unsafe { read_ptr(tso, TSO_TREC) };
            let outer = unsafe { read_ptr(trec, TREC_OUTER) };
            unsafe {
                stmAbortTransaction(cap, trec);
                stmFreeAbortedTRec(cap, trec);
                write_ptr(tso, TSO_TREC, outer);
            }
        } else if kind == CATCH_RETRY_FRAME_TYPE {
            unsafe { stmAbortNestedCatchRetryTransaction(cap.cast(), tso, frame) };
        } else if kind != CATCH_FRAME_TYPE {
            let flags = unsafe { flags_slot(tso) };
            if info == (&raw const stg_unmaskAsyncExceptionszh_ret_info).cast_mut() {
                flags.fetch_and(!(BLOCKEX | INTERRUPTIBLE), Ordering::Relaxed);
            } else if info == (&raw const stg_maskAsyncExceptionszh_ret_info).cast_mut() {
                flags.fetch_or(BLOCKEX | INTERRUPTIBLE, Ordering::Relaxed);
            } else if info == (&raw const stg_maskUninterruptiblezh_ret_info).cast_mut() {
                let old = flags.load(Ordering::Relaxed);
                flags.store((old | BLOCKEX) & !INTERRUPTIBLE, Ordering::Relaxed);
            }
            if info == (&raw const stg_ctoi_t_info).cast_mut() {
                unsafe {
                    write_word(
                        tso,
                        TSO_TUPLE_SPILL,
                        word(frame, CTOI_SPILL_WORD * WORD_BYTES),
                    );
                }
            }
        }
        frame = frame.wrapping_add(unsafe { frame_words(frame, info, kind) } * WORD_BYTES);
    }

    #[cfg(ghc_rts_debug)]
    if unsafe { (&raw const RtsFlags).add(FLAGS_SANITY).read() } != 0 {
        unsafe { checkTSO(tso) };
    }
    unsafe {
        if AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Relaxed)
            != NOT_BLOCKED_VALUE as u32
        {
            appendToRunQueue(cap, tso);
            AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast())
                .store(NOT_BLOCKED_VALUE as u32, Ordering::Release);
        }
    }
    tso
}
