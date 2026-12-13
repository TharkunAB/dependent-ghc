#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU8, AtomicU32, Ordering};

include!(env!("NONMOVING_TSO_STACK_LAYOUT_RS"));

unsafe extern "C" {
    static stg_NO_TREC_closure: u8;
    static stg_END_STM_CHUNK_LIST_closure: u8;
    static nonmovingMarkEpoch: u8;
    fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8);
    fn ghc_rust_nonmoving_mark_fun_args(queue: *mut u8, fun: *mut u8, args: *mut u8, count: usize);
    fn ghc_rust_nonmoving_needs_mark(closure: *mut u8) -> bool;
    fn ghc_rust_nonmoving_finish_mark(closure: *mut u8);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn read_pointer(base: *const u8, offset: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(base.add(offset).cast_mut().cast()).load(Ordering::Acquire) }
}

#[inline]
unsafe fn push(queue: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure_(queue, closure) }
}

#[inline]
fn advance(start: *mut usize, words: usize) -> *mut usize {
    let bytes = words
        .checked_mul(core::mem::size_of::<usize>())
        .unwrap_or_else(|| unsafe { barf(c"native remembered set: stack size overflow".as_ptr()) });
    let address = start.addr().checked_add(bytes).unwrap_or_else(|| unsafe {
        barf(c"native remembered set: stack address overflow".as_ptr())
    });
    ptr::with_exposed_provenance_mut(address)
}

unsafe fn trace_trec(queue: *mut u8, mut trec: *mut u8) {
    unsafe {
        let no_trec = ptr::addr_of!(stg_NO_TREC_closure).cast_mut();
        let end_chunk = ptr::addr_of!(stg_END_STM_CHUNK_LIST_closure).cast_mut();
        while trec != no_trec {
            let mut chunk = read_pointer(trec, TREC_CURRENT_CHUNK);
            push(queue, trec);
            while chunk != end_chunk {
                push(queue, chunk);
                let count = read::<usize>(chunk, CHUNK_NEXT_IDX);
                if count > TREC_MAX {
                    barf(c"native remembered set: invalid transaction chunk".as_ptr());
                }
                for index in 0..count {
                    let entry = chunk.add(CHUNK_ENTRIES + index * TREC_ENTRY_BYTES);
                    for offset in [ENTRY_TVAR, ENTRY_EXPECTED, ENTRY_NEW] {
                        push(queue, read_pointer(entry, offset));
                    }
                }
                chunk = read_pointer(chunk, CHUNK_PREV);
            }
            trec = read_pointer(trec, TREC_ENCLOSING);
        }
    }
}

unsafe fn trace_tso(queue: *mut u8, tso: *mut u8) {
    unsafe {
        let bound = read_pointer(tso, TSO_BOUND);
        if !bound.is_null() {
            push(queue, read_pointer(bound, INCALL_TSO));
        }
        for offset in [TSO_BLOCKED_EXCEPTIONS, TSO_BQ] {
            push(queue, read_pointer(tso, offset));
        }
        trace_trec(queue, read_pointer(tso, TSO_TREC));
        for offset in [TSO_STACKOBJ, TSO_LINK] {
            push(queue, read_pointer(tso, offset));
        }
        let label = read_pointer(tso, TSO_LABEL);
        if !label.is_null() {
            push(queue, label);
        }
        let why =
            AtomicU32::from_ptr(tso.add(TSO_WHY_BLOCKED).cast()).load(Ordering::Acquire) as usize;
        if why & BLOCK_INFO_CLOSURE_MASK_VALUE == 0 {
            push(queue, read_pointer(tso, TSO_BLOCK_INFO));
        }
    }
}

unsafe fn scan_small(queue: *mut u8, args: *mut usize, count: usize, bits: usize) {
    unsafe {
        for index in 0..count {
            if (bits >> index) & 1 == 0 {
                push(
                    queue,
                    AtomicPtr::from_ptr(advance(args, index).cast()).load(Ordering::Acquire),
                );
            }
        }
    }
}

unsafe fn scan_large(queue: *mut u8, args: *mut usize, bitmap: *mut usize, count: usize) {
    unsafe {
        if bitmap.read() < count {
            barf(c"native remembered set: large bitmap too short".as_ptr());
        }
        for index in 0..count {
            let bits = bitmap.add(1 + index / usize::BITS as usize).read();
            if (bits >> (index % usize::BITS as usize)) & 1 == 0 {
                push(
                    queue,
                    AtomicPtr::from_ptr(advance(args, index).cast()).load(Ordering::Acquire),
                );
            }
        }
    }
}

unsafe fn follow_srt(queue: *mut u8, info: *mut u8) {
    unsafe {
        let offset = info.sub(INFO_SRT_BACK).cast::<i32>().read() as isize;
        if offset != 0 {
            push(queue, info.wrapping_offset(offset));
        }
    }
}

unsafe fn trace_stack(queue: *mut u8, stack: *mut u8) {
    unsafe {
        let current = read_pointer(stack, STACK_SP).cast::<usize>();
        let size = read::<u32>(stack, STACK_SIZE) as usize;
        let end = advance(stack.add(STACK_PAYLOAD).cast(), size);
        trace_stack_range(queue, current, end);
    }
}

unsafe fn trace_stack_range(queue: *mut u8, mut current: *mut usize, end: *mut usize) {
    unsafe {
        if current > end {
            barf(c"native remembered set: stack pointer exceeds payload".as_ptr());
        }
        while current < end {
            let info = AtomicPtr::from_ptr(current.cast::<*mut u8>()).load(Ordering::Acquire);
            let kind = info.sub(INFO_TYPE_BACK).cast::<u32>().read() as usize;
            let next = match kind {
                TYPE_UPDATE_FRAME => {
                    push(queue, read_pointer(current.cast(), UPDATE_UPDATEE));
                    advance(current, UPDATE_WORDS)
                }
                TYPE_CATCH_STM_FRAME
                | TYPE_CATCH_RETRY_FRAME
                | TYPE_ATOMICALLY_FRAME
                | TYPE_UNDERFLOW_FRAME
                | TYPE_STOP_FRAME
                | TYPE_CATCH_FRAME
                | TYPE_RET_SMALL
                | TYPE_ANN_FRAME => {
                    let bitmap = info.sub(INFO_LAYOUT_BACK).cast::<usize>().read();
                    let count = bitmap & BITMAP_SIZE_MASK_VALUE;
                    let payload = advance(current, 1);
                    scan_small(queue, payload, count, bitmap >> BITMAP_BITS_SHIFT_VALUE);
                    follow_srt(queue, info);
                    advance(payload, count)
                }
                TYPE_RET_BCO => {
                    let bco = read_pointer(current.cast(), core::mem::size_of::<usize>());
                    push(queue, bco);
                    let bitmap = bco.add(BCO_BITMAP).cast::<usize>();
                    let count = bitmap.read();
                    let payload = advance(current, 2);
                    scan_large(queue, payload, bitmap, count);
                    advance(payload, count)
                }
                TYPE_RET_BIG => {
                    let offset = info.sub(INFO_LAYOUT_BACK).cast::<i32>().read() as isize;
                    let bitmap = info.wrapping_offset(offset).cast::<usize>();
                    let count = bitmap.read();
                    let payload = advance(current, 1);
                    scan_large(queue, payload, bitmap, count);
                    follow_srt(queue, info);
                    advance(payload, count)
                }
                TYPE_RET_FUN => {
                    let fun = read_pointer(current.cast(), RET_FUN_FUN);
                    push(queue, fun);
                    let payload = current.cast::<u8>().add(RET_FUN_PAYLOAD);
                    let count = read::<usize>(current.cast(), RET_FUN_SIZE);
                    ghc_rust_nonmoving_mark_fun_args(queue, fun, payload, count);
                    follow_srt(queue, info);
                    advance(payload.cast(), count)
                }
                _ => barf(
                    c"native remembered set: invalid stack frame type %d".as_ptr(),
                    kind as i32,
                ),
            };
            if next <= current || next > end {
                barf(c"native remembered set: stack frame exceeds payload".as_ptr());
            }
            current = next;
        }
    }
}

/// Push roots from a TSO into a nonmoving mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_trace_tso(queue: *mut u8, tso: *mut u8) {
    unsafe { trace_tso(queue, tso) }
}

/// Push roots from a stack into a nonmoving mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_trace_stack(queue: *mut u8, stack: *mut u8) {
    unsafe { trace_stack(queue, stack) }
}

/// Push roots from a stack payload into a nonmoving mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_trace_stack_range(
    queue: *mut u8,
    start: *mut usize,
    end: *mut usize,
) {
    unsafe { trace_stack_range(queue, start, end) }
}

// Note [Nonmoving stack mark handshake]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A stack cannot change while the concurrent marker reads it. Claim the
// current mark epoch before tracing it. If the marker claimed it first,
// wait until its mark bit is set. Only then can the caller change the stack.

/// Snapshot a TSO's old roots before the caller changes it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushTSO(cap: *mut u8, tso: *mut u8) {
    unsafe {
        if ghc_rust_nonmoving_needs_mark(tso) {
            trace_tso(cap.add(CAP_UPD_REM_SET), tso);
            ghc_rust_nonmoving_finish_mark(tso);
        }
    }
}

/// Claim and snapshot a stack before the caller changes it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushStack(cap: *mut u8, stack: *mut u8) {
    unsafe {
        if !ghc_rust_nonmoving_needs_mark(stack) {
            return;
        }
        let marking = AtomicU8::from_ptr(stack.add(STACK_MARKING));
        let epoch = AtomicU8::from_ptr(ptr::addr_of!(nonmovingMarkEpoch).cast_mut())
            .load(Ordering::Acquire);
        let previous = marking.load(Ordering::Relaxed);
        if marking.compare_exchange(previous, epoch, Ordering::AcqRel, Ordering::Acquire)
            == Ok(previous)
            && previous != epoch
        {
            trace_stack(cap.add(CAP_UPD_REM_SET), stack);
            ghc_rust_nonmoving_finish_mark(stack);
        } else {
            while ghc_rust_nonmoving_needs_mark(stack) {
                core::hint::spin_loop();
            }
        }
    }
}
