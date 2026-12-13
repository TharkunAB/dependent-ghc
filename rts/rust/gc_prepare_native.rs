#![no_std]
#![cfg(all(ghc_rts_threaded, not(ghc_rts_profiling)))]

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

include!(env!("GC_PREPARE_LAYOUT_RS"));

#[unsafe(no_mangle)]
pub static mut mark_stack_bd: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut mark_stack_top_bd: *mut u8 = ptr::null_mut();
#[unsafe(no_mangle)]
pub static mut mark_sp: *mut usize = ptr::null_mut();

unsafe extern "C" {
    static RtsFlags: u8;
    static n_capabilities: u32;
    static mut capabilities: *mut *mut u8;
    static mut g0: *mut u8;
    static mut oldest_gen: *mut u8;
    static static_flag: u32;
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

#[inline]
unsafe fn flag<T: Copy>(offset: usize) -> T {
    unsafe { ptr::addr_of!(RtsFlags).add(offset).cast::<T>().read() }
}

#[inline]
unsafe fn cap_at(index: usize) -> *mut u8 {
    unsafe { AtomicPtr::from_ptr(capabilities.add(index)).load(Ordering::Relaxed) }
}

/// Reset one GC thread before its next collection.
///
/// # Safety
///
/// `gct` must point to a live GC thread record.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_init_thread(gct: *mut u8) {
    unsafe {
        let sentinel = static_flag as usize as *mut u8;
        write(gct, GCT_STATIC_OBJECTS, sentinel);
        write(gct, GCT_SCAVENGED_STATIC_OBJECTS, sentinel);
        write(gct, GCT_SCAN_BD, ptr::null_mut::<u8>());
        let cap = read::<*mut u8>(gct, GCT_CAP);
        write(gct, GCT_MUT_LISTS, read::<*mut u8>(cap, CAP_MUT_LISTS));
        write(gct, GCT_EVAC_GEN, 0u32);
        write(gct, GCT_FAILED_TO_EVAC, false);
        write(gct, GCT_EAGER_PROMOTION, true);
        for offset in [
            GCT_SELECTOR_DEPTH,
            GCT_COPIED,
            GCT_SCANNED,
            GCT_ANY_WORK,
            GCT_SCAV_FIND_WORK,
            GCT_MAX_TODO_OVERFLOW,
        ] {
            write(gct, offset, 0usize);
        }
    }
}

// Note [Pinned block transfer]
// ~~~~~~~~~~~~~~~~~~~~~~~~~~~~
// Capabilities own pinned block lists during mutation. GC joins each list
// to the selected generation before it prepares any generation for copying.

/// Transfer capability-local pinned blocks into a generation.
///
/// # Safety
///
/// The collector must own every capability and the storage lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_collect_pinned_blocks(major: bool) {
    unsafe {
        let nonmoving = flag::<bool>(FLAGS_NONMOVING);
        let generation = if nonmoving && major { oldest_gen } else { g0 };
        let count = n_capabilities as usize;
        for index in 0..count {
            let cap = cap_at(index);
            let list: *mut u8 =
                AtomicPtr::from_ptr(cap.add(CAP_PINNED).cast()).load(Ordering::Relaxed);
            let mut last = ptr::null_mut::<u8>();
            let mut block = list;
            while !block.is_null() {
                if nonmoving && major {
                    let flags = read::<u16>(block, BDESC_FLAGS);
                    write(block, BDESC_FLAGS, flags | BF_NONMOVING_VALUE as u16);
                    write(block, BDESC_GEN, oldest_gen);
                    write(block, BDESC_GEN_NO, read::<u32>(oldest_gen, GEN_NO) as u16);
                    let start = read::<*mut usize>(block, BDESC_START);
                    let free = read::<*mut usize>(block, BDESC_FREE);
                    let words = free.offset_from(start) as usize;
                    let old_words = read::<usize>(oldest_gen, GEN_N_LARGE_WORDS);
                    write(oldest_gen, GEN_N_LARGE_WORDS, old_words.wrapping_add(words));
                    let old_blocks = read::<usize>(oldest_gen, GEN_N_LARGE_BLOCKS);
                    write(
                        oldest_gen,
                        GEN_N_LARGE_BLOCKS,
                        old_blocks.wrapping_add(read::<u32>(block, BDESC_BLOCKS) as usize),
                    );
                }
                last = block;
                block = read(block, BDESC_LINK);
            }
            if !last.is_null() {
                let old_head = read::<*mut u8>(generation, GEN_LARGE_OBJECTS);
                write(last, BDESC_LINK, old_head);
                if !old_head.is_null() {
                    write(old_head, BDESC_BACK, last);
                }
                write(generation, GEN_LARGE_OBJECTS, list);
                AtomicPtr::<u8>::from_ptr(cap.add(CAP_PINNED).cast())
                    .store(ptr::null_mut::<u8>(), Ordering::Relaxed);
            }
        }
    }
}

/// Allocate the oldest generation's mark stack when needed.
///
/// # Safety
///
/// The collector must own the storage lock.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ghc_rust_gc_prepare_mark_stack(major: bool) {
    unsafe {
        if major && read::<i32>(oldest_gen, GEN_MARK) != 0 {
            let block = allocBlock().cast::<u8>();
            mark_stack_bd = block;
            mark_stack_top_bd = block;
            write(block, BDESC_LINK, ptr::null_mut::<u8>());
            write(block, BDESC_BACK, ptr::null_mut::<u8>());
            mark_sp = read(block, BDESC_START);
        } else {
            mark_stack_bd = ptr::null_mut();
            mark_stack_top_bd = ptr::null_mut();
            mark_sp = ptr::null_mut();
        }
    }
}
