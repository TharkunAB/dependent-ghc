#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("GC_SCAVENGE_FUN_ARGS_LAYOUT_RS"));

unsafe extern "C" {
    static stg_arg_bitmaps: usize;
    fn barf(format: *const c_char, ...) -> !;
    fn ghc_rust_gc_evacuate_root(gct: *mut u8, slot: *mut *mut u8);
}

#[inline]
fn advance(start: *mut usize, count: usize) -> *mut usize {
    let bytes = count
        .checked_mul(core::mem::size_of::<usize>())
        .unwrap_or_else(|| unsafe { barf(c"native GC: argument block size overflow".as_ptr()) });
    let address = start
        .addr()
        .checked_add(bytes)
        .unwrap_or_else(|| unsafe { barf(c"native GC: argument address overflow".as_ptr()) });
    ptr::with_exposed_provenance_mut(address)
}

unsafe fn scan_small(gct: *mut u8, args: *mut usize, count: usize, mut bits: usize) {
    unsafe {
        for index in 0..count {
            if bits & 1 == 0 {
                ghc_rust_gc_evacuate_root(gct, advance(args, index).cast());
            }
            bits >>= 1;
        }
    }
}

unsafe fn scan_large(gct: *mut u8, args: *mut usize, count: usize, bitmap: *mut usize) {
    unsafe {
        if bitmap.read() < count {
            barf(c"native GC: argument bitmap too short".as_ptr());
        }
        let word_bits = usize::BITS as usize;
        for index in 0..count {
            let bits = bitmap.add(1 + index / word_bits).read();
            if (bits >> (index % word_bits)) & 1 == 0 {
                ghc_rust_gc_evacuate_root(gct, advance(args, index).cast());
            }
        }
    }
}

// Note [Native function argument bitmap]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// A PAP scans only its applied arguments. A RET_FUN frame passes its cached
// full argument count. Both use the function's bitmap to select pointer slots.

/// Scan an applied function's argument block.
///
/// # Safety
///
/// `fun` is a valid function or BCO. `args` holds `count` argument words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_fun_args(
    gct: *mut u8,
    fun: *mut u8,
    args: *mut usize,
    count: usize,
) -> *mut usize {
    unsafe {
        let untagged = ptr::with_exposed_provenance_mut::<u8>(fun.addr() & !TAG_MASK_VALUE);
        let info = AtomicPtr::from_ptr(untagged.cast::<*mut u8>()).load(Ordering::Acquire);
        let kind = info.sub(FUN_TYPE_BACK).cast::<u32>().read() as usize;
        match kind {
            ARG_GEN_VALUE => {
                let bitmap = info.sub(FUN_BITMAP_BACK).cast::<usize>().read();
                if count > (bitmap & BITMAP_SIZE_MASK_VALUE) {
                    barf(c"native GC: function bitmap too short".as_ptr());
                }
                scan_small(gct, args, count, bitmap >> BITMAP_BITS_SHIFT_VALUE);
            }
            ARG_GEN_BIG_VALUE => {
                let offset = info.sub(FUN_BITMAP_BACK).cast::<i32>().read() as isize;
                scan_large(gct, args, count, info.wrapping_offset(offset).cast());
            }
            ARG_BCO_VALUE => {
                scan_large(gct, args, count, untagged.add(BCO_BITMAP).cast());
            }
            _ => {
                if kind >= ARG_BITMAP_TABLE_LEN {
                    barf(c"native GC: invalid function argument type".as_ptr());
                }
                let bitmap = ptr::addr_of!(stg_arg_bitmaps).add(kind).read();
                if count > (bitmap & BITMAP_SIZE_MASK_VALUE) {
                    barf(c"native GC: canned bitmap too short".as_ptr());
                }
                scan_small(gct, args, count, bitmap >> BITMAP_BITS_SHIFT_VALUE);
            }
        }
        advance(args, count)
    }
}

/// Scan the function pointer and arguments of a PAP or AP closure.
///
/// # Safety
///
/// `closure` is a copied PAP or AP owned by `gct`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_scavenge_pap(
    gct: *mut u8,
    closure: *mut usize,
    kind: u32,
) -> *mut usize {
    unsafe {
        let (fun_offset, count_offset, args_offset) = match kind as usize {
            TYPE_PAP => (PAP_FUN, PAP_N_ARGS, PAP_PAYLOAD),
            TYPE_AP => (AP_FUN, AP_N_ARGS, AP_PAYLOAD),
            _ => barf(c"native GC: invalid applied function type".as_ptr()),
        };
        let bytes = closure.cast::<u8>();
        let fun_slot = bytes.add(fun_offset).cast::<*mut u8>();
        ghc_rust_gc_evacuate_root(gct, fun_slot);
        let count = bytes.add(count_offset).cast::<u32>().read() as usize;
        let args = bytes.add(args_offset).cast::<usize>();
        ghc_rust_gc_scavenge_fun_args(gct, fun_slot.read(), args, count)
    }
}
