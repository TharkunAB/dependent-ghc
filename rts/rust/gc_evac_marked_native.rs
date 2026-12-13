#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;

include!(env!("GC_EVAC_MARKED_LAYOUT_RS"));

const WORD_BYTES: usize = core::mem::size_of::<usize>();
const WORD_BITS: usize = WORD_BYTES * 8;

unsafe extern "C" {
    static mut mark_stack_bd: *mut u8;
    static mut mark_stack_top_bd: *mut u8;
    static mut mark_sp: *mut usize;
    fn allocBlock() -> *mut c_void;
}

#[inline]
unsafe fn read<T: Copy>(base: *const u8, offset: usize) -> T {
    unsafe { base.add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn write<T>(base: *mut u8, offset: usize, value: T) {
    unsafe { base.add(offset).cast::<T>().write(value) }
}

/// Mark a compacting-generation closure and push it for scanning.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_evacuate_marked(
    _gct: *mut u8,
    closure: *mut u8,
    descriptor: *mut u8,
) {
    unsafe {
        let start: *mut u8 = read(descriptor, BD_START);
        let word = (closure.addr() - start.addr()) / WORD_BYTES;
        let bitmap: *mut usize = read(descriptor, BD_BITMAP);
        let entry = bitmap.add(word / WORD_BITS);
        let mask = 1usize << (word % WORD_BITS);
        if entry.read() & mask != 0 {
            return;
        }
        entry.write(entry.read() | mask);

        let slot = mark_sp;
        slot.write(closure.addr());
        mark_sp = slot.add(1);
        if mark_sp.addr() & BLOCK_MASK_VALUE == 0 {
            let back: *mut u8 = read(mark_stack_bd, BD_BACK);
            if back.is_null() {
                let next = allocBlock().cast::<u8>();
                write(next, BD_LINK, mark_stack_bd);
                write(next, BD_BACK, core::ptr::null_mut::<u8>());
                write(mark_stack_bd, BD_BACK, next);
                mark_stack_top_bd = next;
                mark_stack_bd = next;
            } else {
                mark_stack_bd = back;
            }
            mark_sp = read(mark_stack_bd, BD_START);
        }
    }
}
