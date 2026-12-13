#![no_std]
#![cfg(not(ghc_rts_profiling))]

use core::ffi::c_void;
use core::mem::size_of;
use core::sync::atomic::{AtomicPtr, AtomicU32, Ordering};

include!(env!("RAISE_EXCEPTION_SCAN_LAYOUT_RS"));

type Ptr = *mut u8;
const WORD_BYTES: usize = size_of::<usize>();
const BLOCKEX: u32 = TSO_BLOCKEX_VALUE as u32;
const INTERRUPTIBLE: u32 = TSO_INTERRUPTIBLE_VALUE as u32;

unsafe extern "C" {
    static stg_raise_info: u8;
    static stg_unmaskAsyncExceptionszh_ret_info: u8;
    static stg_maskAsyncExceptionszh_ret_info: u8;
    static stg_maskUninterruptiblezh_ret_info: u8;
    static stg_ctoi_t_info: u8;
    fn allocate(cap: *mut c_void, words: usize) -> Ptr;
    fn updateThunk(cap: *mut c_void, tso: Ptr, updatee: Ptr, value: Ptr);
    fn threadStackUnderflow(cap: *mut c_void, tso: Ptr) -> usize;
    fn stmAbortNestedCatchRetryTransaction(cap: Ptr, tso: Ptr, frame: Ptr);
}

#[inline]
unsafe fn word(base: *const u8, offset: usize) -> usize {
    unsafe { base.add(offset).cast::<usize>().read() }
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

// Note [Native synchronous exception scan]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The scanner saves the first catch, atomically, or stop frame in the TSO
// stack object. It updates suspended thunks with one shared raise thunk.
// An underflow transfers the scan to the next stack chunk. Masking return
// frames restore the state that preceded the discarded stack segment.

/// Find the frame that handles a synchronous exception.
///
/// # Safety
///
/// The caller must own the current capability and TSO. The stack and
/// exception must remain live while the scan updates thunks.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn raiseExceptionHelper(reg: Ptr, tso: Ptr, exception: Ptr) -> usize {
    let cap = reg.wrapping_sub(CAP_REG_OFFSET);
    let mut stack = unsafe { read_ptr(tso, TSO_STACKOBJ) };
    let mut frame = unsafe { read_ptr(stack, STACK_SP) };
    let mut raise_closure: Ptr = core::ptr::null_mut();
    loop {
        let info = unsafe { frame_info(frame) };
        let kind = unsafe { frame_type(info) };
        let next = frame.wrapping_add(unsafe { frame_words(frame, info, kind) } * WORD_BYTES);
        if kind == UPDATE_FRAME_TYPE {
            if raise_closure.is_null() {
                raise_closure = unsafe { allocate(cap.cast(), THUNK_WORDS + 1) };
                unsafe {
                    AtomicPtr::from_ptr(raise_closure.add(THUNK_INFO).cast())
                        .store((&raw const stg_raise_info).cast_mut(), Ordering::Relaxed);
                    write_ptr(raise_closure, THUNK_EXCEPTION, exception);
                }
            }
            unsafe { updateThunk(cap.cast(), tso, read_ptr(frame, UPDATEE), raise_closure) };
        } else if kind == ATOM_FRAME_TYPE
            || kind == CATCH_FRAME_TYPE
            || kind == CATCH_STM_FRAME_TYPE
            || kind == STOP_FRAME_TYPE
        {
            unsafe { write_ptr(stack, STACK_SP, frame) };
            return kind;
        } else if kind == UNDERFLOW_FRAME_TYPE {
            unsafe {
                write_ptr(stack, STACK_SP, frame);
                threadStackUnderflow(cap.cast(), tso);
                stack = read_ptr(tso, TSO_STACKOBJ);
                frame = read_ptr(stack, STACK_SP);
            }
            continue;
        } else if kind == CATCH_RETRY_FRAME_TYPE {
            unsafe { stmAbortNestedCatchRetryTransaction(cap, tso, frame) };
        } else {
            let flags = unsafe { AtomicU32::from_ptr(tso.add(TSO_FLAGS).cast()) };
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
                    tso.add(TSO_TUPLE_SPILL)
                        .cast::<usize>()
                        .write(word(frame, CTOI_SPILL_WORD * WORD_BYTES));
                }
            }
        }
        frame = next;
    }
}
