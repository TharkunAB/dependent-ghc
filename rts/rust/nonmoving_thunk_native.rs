#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("NONMOVING_THUNK_LAYOUT_RS"));

unsafe extern "C" {
    static stg_WHITEHOLE_info: u8;
    static stg_arg_bitmaps: usize;
    fn markQueuePushClosure_(queue: *mut u8, closure: *mut u8);
    fn barf(format: *const c_char, ...) -> !;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
fn untag(pointer: *mut u8) -> *mut u8 {
    ptr::with_exposed_provenance_mut(pointer.addr() & !TAG_MASK_VALUE)
}

#[inline]
unsafe fn queue_for(cap: *mut u8) -> *mut u8 {
    unsafe { cap.add(CAP_UPD_REM_SET) }
}

#[inline]
unsafe fn push(queue: *mut u8, closure: *mut u8) {
    unsafe { markQueuePushClosure_(queue, closure) }
}

unsafe fn push_srt(queue: *mut u8, info: *const u8) {
    unsafe {
        let offset = read::<i32>(info, THUNK_INFO_SRT) as isize;
        if offset != 0 {
            let srt = info.wrapping_add(THUNK_INFO_BYTES).wrapping_offset(offset);
            push(queue, srt.cast_mut());
        }
    }
}

unsafe fn mark_args(queue: *mut u8, fun: *mut u8, args: *mut u8, count: usize) {
    unsafe {
        let fun = untag(fun);
        let info = AtomicPtr::from_ptr(fun.cast::<*mut u8>()).load(Ordering::Acquire);
        let table = info.sub(FUN_INFO_BYTES);
        let kind = read::<u32>(table, FUN_TYPE) as usize;
        let (bitmap, large) = match kind {
            ARG_GEN_VALUE => (read::<usize>(table, FUN_BITMAP), false),
            ARG_GEN_BIG_VALUE => {
                let offset = read::<i32>(table, FUN_BITMAP) as isize;
                let bits = table.wrapping_add(FUN_INFO_BYTES).wrapping_offset(offset);
                (bits.addr(), true)
            }
            ARG_BCO_VALUE => (fun.add(BCO_BITMAP).addr(), true),
            _ => {
                if kind >= ARG_BITMAP_TABLE_LEN {
                    barf(c"native remembered set: invalid function argument type".as_ptr());
                }
                (ptr::addr_of!(stg_arg_bitmaps).add(kind).read(), false)
            }
        };
        if large {
            let bits = ptr::with_exposed_provenance::<usize>(bitmap);
            if bits.read() < count {
                barf(c"native remembered set: argument bitmap too short".as_ptr());
            }
            for index in 0..count {
                let word = bits.add(1 + index / usize::BITS as usize).read();
                if (word >> (index % usize::BITS as usize)) & 1 == 0 {
                    push(queue, read(args, index * core::mem::size_of::<usize>()));
                }
            }
        } else {
            if count > (bitmap & BITMAP_SIZE_MASK_VALUE) {
                barf(c"native remembered set: argument bitmap too short".as_ptr());
            }
            let bits = bitmap >> BITMAP_BITS_SHIFT_VALUE;
            for index in 0..count {
                if (bits >> index) & 1 == 0 {
                    push(queue, read(args, index * core::mem::size_of::<usize>()));
                }
            }
        }
    }
}

/// Push the pointer arguments of an applied function.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_mark_fun_args(
    queue: *mut u8,
    fun: *mut u8,
    args: *mut u8,
    count: usize,
) {
    unsafe { mark_args(queue, fun, args, count) }
}

// Note [Thunk update snapshot]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A thunk update can remove the collector's last path to a free variable.
// Push its SRT and pointer fields before the update publishes an indirection.
// A WHITEHOLE protects the thunk header while another thread changes it.

/// Push the free variables of a thunk before its update.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushThunk(cap: *mut u8, thunk: *mut u8) {
    unsafe {
        let info_slot = thunk.add(THUNK_INFO_PTR).cast::<*mut u8>();
        let whitehole = ptr::addr_of!(stg_WHITEHOLE_info).cast_mut();
        let info = loop {
            let info = AtomicPtr::from_ptr(info_slot).load(Ordering::Relaxed);
            if info != whitehole {
                break info;
            }
            core::hint::spin_loop();
        };
        updateRemembSetPushThunkEager(cap, info.sub(THUNK_INFO_BYTES), thunk);
    }
}

/// Push thunk roots from an already read info table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushThunkEager(
    cap: *mut u8,
    info: *const u8,
    thunk: *mut u8,
) {
    unsafe { trace_thunk(queue_for(cap), info, thunk) }
}

/// Push a thunk's pointer fields into a nonmoving mark queue.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_nonmoving_trace_thunk(
    queue: *mut u8,
    info: *const u8,
    thunk: *mut u8,
) {
    unsafe { trace_thunk(queue, info, thunk) }
}

unsafe fn trace_thunk(queue: *mut u8, info: *const u8, thunk: *mut u8) {
    unsafe {
        let kind = read::<u32>(info, THUNK_INFO_TYPE) as usize;
        match kind {
            TYPE_THUNK | TYPE_THUNK_1_0 | TYPE_THUNK_0_1 | TYPE_THUNK_2_0 | TYPE_THUNK_1_1
            | TYPE_THUNK_0_2 => {
                push_srt(queue, info);
                let pointers = read::<u32>(info, THUNK_INFO_PTRS) as usize;
                for index in 0..pointers {
                    push(
                        queue,
                        read(thunk, THUNK_PAYLOAD + index * core::mem::size_of::<usize>()),
                    );
                }
            }
            TYPE_THUNK_SELECTOR => push(queue, read(thunk, SELECTOR_SELECTEE)),
            TYPE_AP => {
                let fun = read::<*mut u8>(thunk, AP_FUN);
                push(queue, fun);
                let count = read::<u32>(thunk, AP_N_ARGS) as usize;
                mark_args(queue, fun, thunk.add(AP_PAYLOAD), count);
            }
            TYPE_BLACKHOLE => {}
            TYPE_IND => {
                let slot = thunk.add(IND_INDIRECTEE).cast::<*mut u8>();
                push(queue, AtomicPtr::from_ptr(slot).load(Ordering::Acquire));
            }
            TYPE_WHITEHOLE => barf(c"native remembered set: eager WHITEHOLE thunk".as_ptr()),
            _ => barf(
                c"native remembered set: invalid thunk type %d".as_ptr(),
                kind as i32,
            ),
        }
    }
}

/// Push thunk roots from an STG register table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn updateRemembSetPushThunk_(reg: *mut u8, thunk: *mut u8) {
    unsafe { updateRemembSetPushThunk(reg.sub(CAP_REG_OFFSET), thunk) }
}
