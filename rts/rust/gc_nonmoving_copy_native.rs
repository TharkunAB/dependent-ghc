#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_char;
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};

include!(env!("GC_NONMOVING_COPY_LAYOUT_RS"));

unsafe extern "C" {
    static mut oldest_gen: *mut u8;
    static major_gc: bool;
    static deadlock_detect_gc: bool;
    fn allocGroup(count: usize) -> *mut u8;
    fn todo_block_full(size: u32, workspace: *mut u8) -> *mut usize;
    fn markQueuePushClosureGC(queue: *mut u8, closure: *mut u8);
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

// Note [Simple nonmoving copy allocation]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// The first native allocator gives each promoted closure a large-object block
// group. This keeps the closure address stable and uses the existing large
// scanner and generation lists. The block cost is high for small closures.

/// Allocate a copy in the nonmoving or younger generation.
///
/// # Safety
///
/// `gct` owns the workspaces and the caller will fill the returned words.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_alloc_nonmoving_copy(
    gct: *mut u8,
    size_words: u32,
    generation_no: u32,
) -> *mut usize {
    unsafe {
        if size_words == 0 {
            barf(c"native nonmoving copy: zero-size closure".as_ptr());
        }
        let oldest_no = read::<u32>(oldest_gen, GEN_NO);
        if generation_no > oldest_no {
            barf(c"native nonmoving copy: invalid generation".as_ptr());
        }
        if generation_no < oldest_no
            && !AtomicBool::from_ptr(ptr::addr_of!(deadlock_detect_gc).cast_mut())
                .load(Ordering::Relaxed)
        {
            let ws = gct.add(GCT_GENS + generation_no as usize * WORKSPACE_BYTES);
            let start = read::<*mut usize>(ws, WS_TODO_FREE);
            let next = start.wrapping_add(size_words as usize);
            write(ws, WS_TODO_FREE, next);
            if next > read::<*mut usize>(ws, WS_TODO_LIM) {
                return todo_block_full(size_words, ws);
            }
            return start;
        }

        let blocks = (size_words as usize).div_ceil(BLOCK_WORDS);
        let descriptor = allocGroup(blocks);
        if descriptor.is_null() {
            barf(c"native nonmoving copy: block allocation failed".as_ptr());
        }
        let start = read::<*mut usize>(descriptor, BDESC_START);
        write(descriptor, BDESC_FREE, start.add(size_words as usize));
        write(descriptor, BDESC_GEN, oldest_gen);
        write(descriptor, BDESC_GEN_NO, oldest_no as u16);
        let to = read::<*mut u8>(oldest_gen, GEN_TO);
        write(descriptor, BDESC_DEST_NO, read::<u32>(to, GEN_NO) as u16);
        write(
            descriptor,
            BDESC_FLAGS,
            (BF_LARGE_VALUE | BF_NONMOVING_VALUE) as u16,
        );
        write(descriptor, BDESC_BACK, ptr::null_mut::<u8>());
        let ws = gct.add(GCT_GENS + oldest_no as usize * WORKSPACE_BYTES);
        write(descriptor, BDESC_LINK, read::<*mut u8>(ws, WS_TODO_LARGE));
        write(ws, WS_TODO_LARGE, descriptor);
        let copied = read::<usize>(gct, GCT_COPIED);
        write(gct, GCT_COPIED, copied.wrapping_add(size_words as usize));

        if AtomicBool::from_ptr(ptr::addr_of!(major_gc).cast_mut()).load(Ordering::Relaxed)
            && !AtomicBool::from_ptr(ptr::addr_of!(deadlock_detect_gc).cast_mut())
                .load(Ordering::Relaxed)
        {
            let cap = read::<*mut u8>(gct, GCT_CAP);
            markQueuePushClosureGC(cap.add(CAP_UPD_REM_SET), start.cast());
        }
        start
    }
}
